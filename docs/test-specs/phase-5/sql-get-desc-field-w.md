# SQLGetDescFieldW (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdescfield-function?view=sql-server-ver17
- Field classification: https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17

## Reference digest
Verbatim from the SQLGetDescField page above (fetched once; do not refetch this session).
The wide form shares the ANSI entrypoint's arguments and rules except as noted
in *BufferLength* and *StringLengthPtr*.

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

### Field classification (SQLSetDescField page)
Header fields: SQL_DESC_ALLOC_TYPE, SQL_DESC_ARRAY_SIZE, SQL_DESC_ARRAY_STATUS_PTR,
SQL_DESC_BIND_OFFSET_PTR, SQL_DESC_BIND_TYPE, SQL_DESC_COUNT,
SQL_DESC_ROWS_PROCESSED_PTR. Record fields: the remaining SQL_DESC_* fields
read here. SQL_DESC_ALLOC_TYPE is read-only on every descriptor; SQL_DESC_COUNT
is read-only on the IRD; SQL_DESC_ROWS_PROCESSED_PTR is unused on the application
descriptors and is a header field (not an IPD record field). "The *RecNumber*
argument is ignored for header fields."
SQLSetDescField field table, verbatim: `SQL_DESC_ROWS_PROCESSED_PTR` =
`SQLULEN *`, `IRD: R/W IPD: R/W`, `IRD: Null ptr IPD: Null ptr` (ARD/APD:
Unused). An unset IRD/IPD header therefore reads as a null pointer with
SQL_SUCCESS.

## Scenarios
- `get_desc_field_w_ird_names_after_execute` - wide character IRD reads after SQLExecDirectW; an alias with a BMP accent and an astral code point round-trips in UTF-16LE and reports a byte length.
- `get_desc_field_w_ird_metadata_after_execute` - numeric IRD record parity through SQLGetDescFieldW; integer fields ignore BufferLength.
- `get_desc_field_w_ard_binding_after_bind_col` - numeric and pointer ARD record parity after SQLBindCol.
- `get_desc_field_w_header_defaults` - application/IPD header defaults through the wide form; the unset IPD SQL_DESC_ROWS_PROCESSED_PTR is SQL_SUCCESS with a null pointer (reference; the capture's HY091 is a documented deviation). The unset IRD ROWS_PROCESSED_PTR default is the same host rule but is uncaptured.
- `get_desc_field_w_header_with_rec_number` - a header-field read with RecNumber 7 through the wide form returns SQL_SUCCESS with the ARD SQL_DESC_COUNT header value (0); RecNumber is ignored for header fields (reference; the capture's SQL_NO_DATA is a documented deviation, see conflict 6).
- `get_desc_field_w_ird_before_prepare` - an IRD record read before prepare is SQL_NO_DATA with HY007.
- `get_desc_field_w_ird_after_close_cursor` - after SQLExecDirect and SQLCloseCursor an IRD record read is SQL_NO_DATA with HY007.
- `get_desc_field_w_negative_rec_number` - a negative RecNumber on a record field is 07009.
- `get_desc_field_w_bookmark_rec_number_ird` - RecNumber 0 on an IRD record field with bookmarks off is 07009.
- `get_desc_field_w_unknown_field_identifier` - an unknown FieldIdentifier on a populated ARD record is HY091.
- `get_desc_field_w_negative_buffer_length` - a negative BufferLength on a character field is HY090.
- `get_desc_field_w_odd_buffer_length` - an odd BufferLength (7) on a character field; the capture tolerates it and truncates to whole UTF-16 units.
- `get_desc_field_w_character_null_value_ptr` - a null ValuePtr writes no text but reports the untruncated UTF-16 byte count.
- `get_desc_field_w_character_truncation` - a short byte buffer truncates an ASCII field with 01004 and the untruncated UTF-16 byte count.
- `get_desc_field_w_truncation_across_surrogate` - a 4-byte buffer against an astral-first IRD NAME; the host mirrors the captured unit-boundary split (see conflicts).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "..."|null, "stringLength": n}`.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `get_desc_field_w_ird_names_after_execute`: IRD rec 1 NAME, LABEL | SQL_SUCCESS | - | return, result; text "café😀", stringLength 12 (x2) |
| `get_desc_field_w_ird_names_after_execute`: IRD rec 1 TYPE_NAME, LOCAL_TYPE_NAME | SQL_SUCCESS | - | return, result; text "nvarchar", stringLength 16 (x2) |
| `get_desc_field_w_ird_metadata_after_execute`: 14 IRD rec-1 fields | SQL_SUCCESS | - | return, result; CONCISE 4, TYPE 4, LENGTH 10, OCTET_LENGTH 4, PRECISION 10, SCALE 0, DISPLAY_SIZE 11, NULLABLE 0, UNSIGNED 0, UPDATABLE 2, AUTO_UNIQUE_VALUE 0, NUM_PREC_RADIX 10, SEARCHABLE 2, FIXED_PREC_SCALE 0 |
| `get_desc_field_w_ard_binding_after_bind_col`: ARD rec 1 | SQL_SUCCESS | - | return, result; CONCISE 1, TYPE 1, OCTET_LENGTH 32, DATA_PTR set, INDICATOR_PTR set, OCTET_LENGTH_PTR set |
| `get_desc_field_w_header_defaults`: ARD/APD COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; COUNT 0, ARRAY_SIZE 1, BIND_TYPE 0 (x2) |
| `get_desc_field_w_header_defaults`: ARD/APD ARRAY_STATUS_PTR, BIND_OFFSET_PTR; IPD ARRAY_STATUS_PTR | SQL_SUCCESS | - | return, result; set false (x5) |
| `get_desc_field_w_header_defaults`: IPD COUNT | SQL_SUCCESS | - | return, result; value 0 |
| `get_desc_field_w_header_defaults`: IPD ROWS_PROCESSED_PTR | SQL_SUCCESS | - | return, result; set false (host rule per the reference; capture says SQL_ERROR/HY091, pending) |
| `get_desc_field_w_header_with_rec_number`: ARD RecNumber 7 COUNT | SQL_SUCCESS | - | return, result; value 0 (host rule per the reference; capture says SQL_NO_DATA, pending) |
| `get_desc_field_w_ird_before_prepare`: IRD rec 1 CONCISE_TYPE | SQL_NO_DATA | HY007 | return, sql_state |
| `get_desc_field_w_ird_after_close_cursor`: IRD rec 1 CONCISE_TYPE | SQL_NO_DATA | HY007 | return, sql_state |
| `get_desc_field_w_negative_rec_number`: ARD RecNumber -1 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_field_w_bookmark_rec_number_ird`: IRD RecNumber 0 CONCISE_TYPE | SQL_ERROR | 07009 | return, sql_state |
| `get_desc_field_w_unknown_field_identifier`: ARD rec 1 FieldIdentifier 9999 | SQL_ERROR | HY091 | return, sql_state |
| `get_desc_field_w_negative_buffer_length`: IRD rec 1 NAME, BufferLength -1 | SQL_ERROR | HY090 | return, sql_state |
| `get_desc_field_w_odd_buffer_length`: IRD rec 1 TYPE_NAME, BufferLength 7 | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "nv", stringLength 16 |
| `get_desc_field_w_character_null_value_ptr`: IRD rec 1 TYPE_NAME, null ValuePtr | SQL_SUCCESS | - | return, result; text null, stringLength 16 |
| `get_desc_field_w_character_truncation`: IRD rec 1 TYPE_NAME, BufferLength 8 | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text "nva", stringLength 16 |
| `get_desc_field_w_truncation_across_surrogate`: IRD rec 1 NAME, BufferLength 4 | SQL_SUCCESS_WITH_INFO | 01004 | return, sql_state, result; text U+FFFD, stringLength 8 |

Setup (non-asserted) steps: ENV/DBC/STM allocation, connect, SQLGetStmtAttr
descriptor handles, SQLExecDirect or SQLExecDirectW, SQLBindCol, SQLCloseCursor.
Setup return codes are skipped by `step_matches`. The two aliased scenarios use
SQLExecDirectW because the ANSI code page cannot encode U+1F600.

The wide IRD detail fields follow the same source as ANSI: when the wire
`Column.detail` field is absent (the mock default), the Part 3 fallback in
`docs/test-specs/phase-10/column-detail-metadata.md` reproduces the table
above; when a detail field is present and valid, the IRD reports the supplied
value verbatim (ADR 0033 / Phase 10 Slice 1), with the wide character fields
using the byte-count `BufferLength`/`StringLengthPtr` rules in the replay plan
below. A malformed present numeric detail value is `SQL_ERROR`/`HY000` at
result installation.

## Replay plan
- Units decision: the reference is clear and the capture agrees that
  SQLGetDescFieldW counts `BufferLength` and `StringLengthPtr` in **bytes** for a
  Unicode value and requires an even `BufferLength`: NAME "café😀" (6 SQLWCHAR
  units) reports `StringLengthPtr` 12, and "nvarchar" (8 units) reports 16. The
  queue goal's SQLWCHAR-unit wording is superseded; no unit conflict.
- `DriverApi` methods needed in `test-harness/src/lib.rs`:
  - `get_desc_field_numeric_w(&self, desc, rec, field) -> (SQLRETURN, SQLLEN)`
  - `get_desc_field_pointer_w(&self, desc, rec, field) -> (SQLRETURN, bool)`
  - `get_desc_field_character_w(&self, desc, rec, field, buffer_length: SQLINTEGER) -> (SQLRETURN, Option<String>, SQLINTEGER)` - UTF-16LE, byte `buffer_length` and byte `StringLengthPtr`, unit-boundary truncation: copy `floor((BufferLength - 2) / 2)` whole units and split a surrogate pair when the last unit is a lone high surrogate (mirrors the capture).
  - `exec_direct_w(&self, stmt, text: &[u16], length: SQLINTEGER) -> SQLRETURN` - carries the non-BMP alias.
  Implement each on both `DriverApi` impls (library and DLL).
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - `SQLGetDescFieldW` and `SQLExecDirectW` are already in `KNOWN_CALLS`; add both to `SUPPORTED_CALLS` when the methods land.
  - `SQLGetDescFieldW` arm: same field-width/kind dispatch as `SQLGetDescField`, but the character arm decodes UTF-16LE and treats `bufferLength`/`stringLength` as bytes. Read SQLSTATE from `SQL_HANDLE_STMT` on the owning statement for the implicit descriptor names (`ard`/`apd`/`ird`/`ipd`/`ipd2`, parent `stmt`/`stmt2`) and from `SQL_HANDLE_DESC` only for an explicit descriptor (`desc`/`src`/`dst`).
  - `SQLExecDirectW` arm: UTF-16LE encode `args.sql`, pass SQL_NTS; diagnostics from `SQL_HANDLE_STMT`.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock`
  plus `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set`. Run
  `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- Golden vs `PENDING_REPLAY` split:
  - Green, in the golden array (13): every scenario except
    `get_desc_field_w_header_defaults` and `get_desc_field_w_header_with_rec_number`.
  - Explicit `PENDING_REPLAY` (2):
    - `get_desc_field_w_header_defaults` - the reference types
      `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` with IRD/IPD R/W and a null
      default; SQLSRV32 returns HY091 on the IPD; the host follows the reference
      (`docs/archive/deferred.md`).
    - `get_desc_field_w_header_with_rec_number` - the reference says `RecNumber`
      is ignored for header fields; SQLSRV32 returns SQL_NO_DATA for ARD
      RecNumber 7 / `SQL_DESC_COUNT`; the host follows the reference and returns
      the header value (`docs/archive/deferred.md`).
    Both names are removed from the golden array.
  - Both truncation scenarios follow the capture (see conflicts 1 and 2).
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact
  SQLSTATE when matched); never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - green, in the golden array (13):
    `get_desc_field_w_ird_names_after_execute`,
    `get_desc_field_w_ird_metadata_after_execute`,
    `get_desc_field_w_ard_binding_after_bind_col`,
    `get_desc_field_w_ird_before_prepare`,
    `get_desc_field_w_ird_after_close_cursor`,
    `get_desc_field_w_negative_rec_number`,
    `get_desc_field_w_bookmark_rec_number_ird`,
    `get_desc_field_w_unknown_field_identifier`,
    `get_desc_field_w_negative_buffer_length`,
    `get_desc_field_w_odd_buffer_length`,
    `get_desc_field_w_character_null_value_ptr`,
    `get_desc_field_w_character_truncation`,
    `get_desc_field_w_truncation_across_surrogate`.
  - explicit `PENDING_REPLAY` (2, stay red until resolved):
    `get_desc_field_w_header_defaults` (reference-first; the capture's IPD
    HY091 is the deviation) and `get_desc_field_w_header_with_rec_number`
    (reference-first; the capture's SQL_NO_DATA is the deviation).
  - diagnostics handle (conflict 4): every SQLSTATE-matched wide scenario reads
    `SQL_HANDLE_STMT` on the owning statement; the golden/`PENDING_REPLAY` split
    above is unchanged, no entry is added or removed, and the capture is
    unchanged.

## Conflicts / pending
1. Truncation across a surrogate pair - **resolved, follow the capture.** SQLSRV32
   writes the lone high surrogate for `SQL_DESC_NAME` "😀ab" with BufferLength 4
   (`01004`, text U+FFFD, `StringLengthPtr` 8). The reference specifies `01004`
   but is silent on surrogate boundaries, so the capture is the oracle, exactly
   as resolved for `SQLNativeSqlW` and `SQLGetCursorNameW` in `docs/archive/deferred.md`:
   the host copies `floor((BufferLength - 2) / 2)` whole units and mirrors the
   captured unit-boundary split even when the last unit is a lone high
   surrogate. No `PENDING_REPLAY` entry. The queue goal's "pair-safe" wording is
   superseded by the capture.
2. Odd BufferLength - **resolved, follow the capture.** The reference's "must be
   an even number" is a caller precondition and its SQLSTATE table defines
   `HY090` only for a negative `BufferLength`, so it defines no outcome for odd.
   SQLSRV32/odbc32 tolerate 7 and keep whole units (`01004`, "nv", length 16);
   the host treats `BufferLength` as bytes and copies
   `floor((BufferLength - 2) / 2)` whole units. This deliberately diverges from
   the `SQLColAttributeW`/`SQLGetInfoW` HY090-on-odd rule because those
   functions' SQLSTATE tables cover an invalid buffer length and this one's does
   not. No `PENDING_REPLAY` entry; `docs/archive/deferred.md` records the decision.
3. Units - **resolved, follow the reference and capture.** Byte counts, not
   SQLWCHAR units. See the replay plan.
4. Descriptor diagnostics - **resolved in the reference's favor; the capture is a documented deviation (no `PENDING_REPLAY` change), per the ANSI spec's conflict 8.** The SQLSTATE paragraph states, verbatim: "an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*." The host therefore clears and posts `SQLGetDescFieldW` diagnostics on the parent statement's diagnostic sink (`SQL_HANDLE_STMT`) for a descriptor associated with a statement — all four implicit descriptors (ARD/APD/IRD/IPD) — and the replay runner reads `SQL_HANDLE_STMT` on the owning statement for `ard`/`apd`/`ird`/`ipd`. An explicitly allocated descriptor that is not bound to any statement has no statement handle, so the host keeps posting on `SQL_HANDLE_DESC` there; that is the documented driver choice where the reference is ambiguous. SQLSRV32/odbc32 posted the captured SQLSTATEs on `SQL_HANDLE_DESC`; that capture stays frozen in the baseline as a documented deviation, never the host expectation. The two negative-argument SQLSTATEs carry Driver Manager message text but stay flex/portable to prove the direct-FFI path. The affected golden scenarios are `get_desc_field_w_ird_before_prepare`, `get_desc_field_w_ird_after_close_cursor`, `get_desc_field_w_negative_rec_number`, `get_desc_field_w_bookmark_rec_number_ird`, `get_desc_field_w_unknown_field_identifier`, `get_desc_field_w_negative_buffer_length`, `get_desc_field_w_odd_buffer_length`, `get_desc_field_w_character_truncation`, and `get_desc_field_w_truncation_across_surrogate` (implicit descriptors, SQLSTATE matched); they stay green once the host and the replay runner post/read `SQL_HANDLE_STMT`, and the capture JSON is unchanged because it records only the SQLSTATE value.
5. IPD/IRD SQL_DESC_ROWS_PROCESSED_PTR - **resolved in the reference's favor;
   the capture is a documented deviation (PENDING_REPLAY).** The reference's
   field table types `SQL_DESC_ROWS_PROCESSED_PTR` as `SQLULEN *` with IRD/IPD
   R/W and a null default, so the host returns SQL_SUCCESS with a null pointer
   for an unset IRD and IPD header. SQLSRV32 returns SQL_ERROR/HY091 on the IPD
   (captured in `get_desc_field_w_header_defaults`); that capture stays frozen
   in the baseline. The IRD default is uncaptured and is covered by the host
   unit test, not the replay; the reference classifies it R/W too. Recorded in
   `docs/archive/deferred.md`.
6. Header-field RecNumber - **resolved in the reference's favor; the capture is
   a documented deviation (PENDING_REPLAY).** The *RecNumber* argument rule
   states, verbatim: "If the *FieldIdentifier* argument indicates a header
   field, *RecNumber* is ignored." The separate Returns rule "SQL_NO_DATA is
   returned if *RecNumber* is greater than the current number of descriptor
   records" is reconciled as applying to record fields only; the explicit
   header-field rule wins for header fields. The host ignores `RecNumber` for
   every header field, removes the application-descriptor positive out-of-range
   gate, and returns SQL_SUCCESS with the ARD SQL_DESC_COUNT header value (0).
   SQLSRV32 returns SQL_NO_DATA for ARD RecNumber 7 / `SQL_DESC_COUNT` (captured
   in `get_desc_field_w_header_with_rec_number`); that capture stays frozen in
   the baseline. The negative-`RecNumber` rule is unaffected: the SQLSTATE
   table's "The *RecNumber* argument was less than 0." (07009) is explicit and
   the host keeps that check. Recorded in `docs/archive/deferred.md`.
