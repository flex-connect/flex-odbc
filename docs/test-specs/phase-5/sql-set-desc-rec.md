# SQLSetDescRec (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17
- Descriptor model: `docs/adr/0006-descriptor-field-api.md` (sections 1-3)
- Read path and shared handles: `docs/test-specs/phase-5/sql-get-desc-field.md`
- Write path and shared field rules: `docs/test-specs/phase-5/sql-set-desc-field.md`

## Reference digest
Verbatim from the page above (fetched once; do not refetch this session).

### Syntax

```cpp
SQLRETURN SQLSetDescRec(
     SQLHDESC      DescriptorHandle,
     SQLSMALLINT   RecNumber,
     SQLSMALLINT   Type,
     SQLSMALLINT   SubType,
     SQLLEN        Length,
     SQLSMALLINT   Precision,
     SQLSMALLINT   Scale,
     SQLPOINTER    DataPtr,
     SQLLEN *      StringLengthPtr,
     SQLLEN *      IndicatorPtr);
```

### Argument rules

*DescriptorHandle* [Input] Descriptor handle. This must not be an IRD handle.

*RecNumber* [Input] Indicates the descriptor record that contains the fields to be set. Descriptor records are numbered from 0, with record number 0 being the bookmark record. This argument must be equal to or greater than 0. If *RecNumber* is greater than the value of SQL\_DESC\_COUNT, SQL\_DESC\_COUNT is changed to the value of *RecNumber*.

*Type* [Input] The value to which to set the SQL\_DESC\_TYPE field for the descriptor record.

*SubType* [Input] For records whose type is SQL\_DATETIME or SQL\_INTERVAL, this is the value to which to set the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field.

*Length* [Input] The value to which to set the SQL\_DESC\_OCTET\_LENGTH field for the descriptor record.

*Precision* [Input] The value to which to set the SQL\_DESC\_PRECISION field for the descriptor record.

*Scale* [Input] The value to which to set the SQL\_DESC\_SCALE field for the descriptor record.

*DataPtr* [Deferred Input or Output] The value to which to set the SQL\_DESC\_DATA\_PTR field for the descriptor record. *DataPtr* can be set to a null pointer.

The *DataPtr* argument can be set to a null pointer to set the SQL\_DESC\_DATA\_PTR field to a null pointer. If the handle in the *DescriptorHandle* argument is associated with an ARD, this unbinds the column.

*StringLengthPtr* [Deferred Input or Output] The value to which to set the SQL\_DESC\_OCTET\_LENGTH\_PTR field for the descriptor record. *StringLengthPtr* can be set to a null pointer to set the SQL\_DESC\_OCTET\_LENGTH\_PTR field to a null pointer.

*IndicatorPtr* [Deferred Input or Output] The value to which to set the SQL\_DESC\_INDICATOR\_PTR field for the descriptor record. *IndicatorPtr* can be set to a null pointer to set the SQL\_DESC\_INDICATOR\_PTR field to a null pointer.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### Diagnostics (SQLSTATE)

When **SQLSetDescRec** returns SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_DESC and a *Handle* of *DescriptorHandle*. The following table lists the SQLSTATE values commonly returned by **SQLSetDescRec** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 07009 | Invalid descriptor index | The *RecNumber* argument was set to 0, and the *DescriptorHandle* referred to an IPD handle. The *RecNumber* argument was less than 0. The *RecNumber* argument was greater than the maximum number of columns or parameters that the data source can support, and the *DescriptorHandle* argument was an APD, IPD, or ARD. The *RecNumber* argument was equal to 0, and the *DescriptorHandle* argument referred to an implicitly allocated APD. (This error does not occur with an explicitly allocated application descriptor because it is not known whether an explicitly allocated application descriptor is an APD or ARD until execute time.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) The *DescriptorHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* with which the *DescriptorHandle* was associated and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *DescriptorHandle*. This asynchronous function was still executing when the **SQLSetDescRec** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *DescriptorHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY016 | Cannot modify an implementation row descriptor | The *DescriptorHandle* argument was associated with an IRD. |
| HY021 | Inconsistent descriptor information | The *Type* field, or any other field associated with the SQL\_DESC\_TYPE field in the descriptor, was not valid or consistent. Descriptor information checked during a consistency check was not consistent. (See "Consistency Checks," later in this section.) |
| HY090 | Invalid string or buffer length | (DM) The driver was an ODBC *2.x* driver, the descriptor was an ARD, the *ColumnNumber* argument was set to 0, and the value specified for the argument *BufferLength* was not equal to 4. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *DescriptorHandle* does not support the function. |

### Comments (excerpt)

An application can call **SQLSetDescRec** to set the following fields for a single column or parameter:

- SQL\_DESC\_TYPE
- SQL\_DESC\_DATETIME\_INTERVAL\_CODE (for records whose type is SQL\_DATETIME or SQL\_INTERVAL)
- SQL\_DESC\_OCTET\_LENGTH
- SQL\_DESC\_PRECISION
- SQL\_DESC\_SCALE
- SQL\_DESC\_DATA\_PTR
- SQL\_DESC\_OCTET\_LENGTH\_PTR
- SQL\_DESC\_INDICATOR\_PTR

Note

If a call to **SQLSetDescRec** fails, the contents of the descriptor record identified by the *RecNumber* argument are undefined.

When binding a column or parameter, **SQLSetDescRec** allows you to change multiple fields affecting the binding without calling **SQLBindCol** or **SQLBindParameter** or making multiple calls to **SQLSetDescField**. **SQLSetDescRec** can set fields on a descriptor not currently associated with a statement. Note that **SQLBindParameter** sets more fields than **SQLSetDescRec**, can set fields on both an APD and an IPD in one call, and does not require a descriptor handle.

Note

The statement attribute SQL\_ATTR\_USE\_BOOKMARKS should always be set before calling **SQLSetDescRec** with a *RecNumber* argument of 0 to set bookmark fields. While this is not mandatory, it is strongly recommended.

### Consistency Checks (excerpt)

A consistency check is performed by the driver automatically whenever an application sets the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescRec** will return SQLSTATE HY021 (Inconsistent descriptor information).

The SQL\_DESC\_DATA\_PTR field of an IPD is not normally set; however, an application can do so to force a consistency check of IPD fields. A consistency check cannot be performed on an IRD. The value that the SQL\_DESC\_DATA\_PTR field of the IPD is set to is not actually stored and cannot be retrieved by a call to **SQLGetDescField** or **SQLGetDescRec**; the setting is made only to force the consistency check.

## Scenarios
- `set_desc_rec_explicit_record_round_trip` - Type, octet length, precision, scale, and the three deferred pointers written on an explicit descriptor record read back; SQL_DESC_TYPE also sets SQL_DESC_CONCISE_TYPE.
- `set_desc_rec_explicit_numeric_precision_scale` - non-zero precision and scale on a numeric type are stored and read back.
- `set_desc_rec_explicit_count_growth` - RecNumber greater than SQL_DESC_COUNT grows the count to that record.
- `set_desc_rec_null_pointers` - null pointer arguments are accepted; a null DataPtr unbinds the record, dropping SQL_DESC_COUNT to 0 so the record field reads SQL_NO_DATA.
- `set_desc_rec_implicit_ard_round_trip` - the statement's implicit ARD accepts a record written through its handle and reads the fields back.
- `set_desc_rec_ard_null_data_ptr_unbinds` - a null DataPtr on the ARD unbinds the column SQLBindCol bound; SQL_DESC_COUNT drops to 0 and the record field reads SQL_NO_DATA.
- `set_desc_rec_implicit_apd_rec_zero` - record 0 on an implicitly allocated APD is captured as SQL_ERROR/07006; the reference and the host rule are SQL_ERROR/07009 (conflict 1, resolved toward the reference).
- `set_desc_rec_negative_rec_number` - RecNumber -1 is SQL_ERROR/07009.
- `set_desc_rec_ipd_bookmark_rec_number` - record 0 on the IPD is SQL_ERROR/07009.
- `set_desc_rec_ird_handle` - an IRD handle is SQL_ERROR/HY016.
- `set_desc_rec_invalid_handle` - a null descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
- `set_desc_rec_wrong_handle_type` - a statement handle passed as SQLHDESC is SQL_INVALID_HANDLE (Driver Manager).

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}` or `{"set": bool}`. A step with `match` `["return"]` asserts only the return code; error steps add `sql_state`; get steps add `result`. A SQL_NO_DATA get step carries `match` `["return", "result"]` but no captured `result`, so only the return code is compared.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `set_desc_rec_explicit_record_round_trip`: SET rec 1 Type SQL_C_CHAR, Length 32, Precision 0, Scale 0, all three pointers buffer | SQL_SUCCESS | - | return |
| `set_desc_rec_explicit_record_round_trip`: GET COUNT, TYPE, CONCISE_TYPE, OCTET_LENGTH, PRECISION, SCALE | SQL_SUCCESS | - | return, result; 1, 1, 1, 32, 0, 0 |
| `set_desc_rec_explicit_record_round_trip`: GET DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; set true (x3) |
| `set_desc_rec_explicit_numeric_precision_scale`: SET rec 1 Type SQL_C_NUMERIC, Length 16, Precision 10, Scale 2 | SQL_SUCCESS | - | return |
| `set_desc_rec_explicit_numeric_precision_scale`: GET TYPE, OCTET_LENGTH, PRECISION, SCALE | SQL_SUCCESS | - | return, result; 2, 16, 10, 2 |
| `set_desc_rec_explicit_count_growth`: SET rec 3 Type SQL_C_CHAR, Length 8; GET COUNT; GET rec 3 TYPE | SQL_SUCCESS | - | return; return, result 3; return, result 1 |
| `set_desc_rec_null_pointers`: SET rec 1 pointers buffer; SET rec 1 pointers null | SQL_SUCCESS | - | return (x2) |
| `set_desc_rec_null_pointers`: GET COUNT; GET rec 1 TYPE, DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS, SQL_NO_DATA (x4) | - | return, result 0; return (x4) |
| `set_desc_rec_implicit_ard_round_trip`: SET ARD rec 1 Type SQL_C_SLONG, Length 4 | SQL_SUCCESS | - | return |
| `set_desc_rec_implicit_ard_round_trip`: GET COUNT, TYPE, OCTET_LENGTH, DATA_PTR, INDICATOR_PTR, OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; 1, -16, 4; set true (x3) |
| `set_desc_rec_ard_null_data_ptr_unbinds`: BindCol col 1 SQL_C_CHAR 32; SET ARD rec 1 DataPtr null | SQL_SUCCESS | - | return (x2) |
| `set_desc_rec_ard_null_data_ptr_unbinds`: GET COUNT; GET rec 1 DATA_PTR | SQL_SUCCESS, SQL_NO_DATA | - | return, result 0; return |
| `set_desc_rec_implicit_apd_rec_zero`: SET APD rec 0 Type SQL_C_CHAR, Length 32 | SQL_ERROR | 07006 (captured; host rule 07009) | return, sql_state |
| `set_desc_rec_negative_rec_number`: SET rec -1 Type SQL_C_CHAR, Length 32 | SQL_ERROR | 07009 | return, sql_state |
| `set_desc_rec_ipd_bookmark_rec_number`: SET IPD rec 0 Type SQL_C_CHAR, Length 32 | SQL_ERROR | 07009 | return, sql_state |
| `set_desc_rec_ird_handle`: SET IRD rec 1 Type SQL_C_CHAR, Length 32 | SQL_ERROR | HY016 | return, sql_state |
| `set_desc_rec_invalid_handle`: SET on a null descriptor handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |
| `set_desc_rec_wrong_handle_type`: SET on a statement handle | SQL_INVALID_HANDLE | - | return, sql_state (never replayed: dm) |

Setup (non-asserted) steps: allocate ENV/DBC, connect, SQLAllocHandle(DESC), SQLAllocHandle(STMT), and the owning statement's SQLGetStmtAttr handle reads (`desc`, `ard`, `apd`, `ipd`, `ird`). The BindCol step in `set_desc_rec_ard_null_data_ptr_unbinds` is captured as an asserted binding step, matching the existing descriptor scenarios.

## Replay plan
- `DriverApi` method needed in `test-harness/src/lib.rs` (matching the capture helper in `ScenarioContext.cs`):
  - `set_desc_rec(&self, desc: SQLHDESC, rec: SQLSMALLINT, type_code: SQLSMALLINT, sub_type: SQLSMALLINT, length: SQLLEN, precision: SQLSMALLINT, scale: SQLSMALLINT, data_ptr: Option<SQLPOINTER>, string_length_ptr: Option<SQLPOINTER>, indicator_ptr: Option<SQLPOINTER>) -> SQLRETURN` - `None` passes a null pointer. Implement it on both the library and DLL `DriverApi` impls with the matching FFI call.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - Add `SQLSetDescRec` to `SUPPORTED_CALLS`. The fixture already adds it to `KNOWN_CALLS`, so `catalog_calls_are_known` passes and the flex/portable scenarios auto-pend until the arm is mapped.
  - Resolve `args.handle` through the existing handle names (`desc`, `ard`, `apd`, `ipd`, `ird`; `stmt`/`null` for the two dm probes).
  - Map `args.type` with the existing `bind_target_type_code` symbol table (this fixture uses `SQL_C_CHAR`, `SQL_C_NUMERIC`, and `SQL_C_SLONG`); pass `args.subType`, `args.length`, `args.precision`, and `args.scale` through.
  - Map `args.dataPtr`, `args.stringLengthPtr`, and `args.indicatorPtr` from `"buffer"` (a non-null anchor) or `"null"`, as the `SQLSetDescField` pointer arm does.
  - Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle, matching the capture.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `catalog_calls_are_known`, `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec adds: `set_desc_rec_implicit_apd_rec_zero`, with the reason that SQLSRV32 returns the captured `07006` while the host follows the reference and returns `07009`. The capture is unchanged. The other nine flex/portable scenarios auto-pend today because `SQLSetDescRec` is in `KNOWN_CALLS` but not in `SUPPORTED_CALLS`; they are not explicit entries.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - auto-pending now on the unmapped `SQLSetDescRec`; golden target (then in the sorted array in `replayable_scenarios_are_the_expected_set`) once the replay arm is mapped (9): `set_desc_rec_explicit_record_round_trip`, `set_desc_rec_explicit_numeric_precision_scale`, `set_desc_rec_explicit_count_growth`, `set_desc_rec_null_pointers`, `set_desc_rec_implicit_ard_round_trip`, `set_desc_rec_ard_null_data_ptr_unbinds`, `set_desc_rec_negative_rec_number`, `set_desc_rec_ipd_bookmark_rec_number`, `set_desc_rec_ird_handle`.
  - explicit `PENDING_REPLAY` entry recording the captured `07006`; the host returns `07009` (1): `set_desc_rec_implicit_apd_rec_zero`. The entry stays until the replay arm lands and the host rule is exercised, then it is re-validated as still red; it never joins the golden array.
  - never replayed (`portability: dm`, reference-only): `set_desc_rec_invalid_handle`, `set_desc_rec_wrong_handle_type`.

## Conflicts / pending
1. `set_desc_rec_implicit_apd_rec_zero` (implicit APD RecNumber 0) - **resolved (architect, 2026-12-06; follow the reference).** The reference's 07009 row says RecNumber 0 on an implicitly allocated APD is `SQL_ERROR`/`07009` for every pointer combination, and an explicitly allocated application descriptor is not subject to this error. SQLSRV32 returns `SQL_ERROR`/`07006` for this write with non-null pointers and `SQL_SUCCESS` when all three pointers are null. The captured `07006` step is unchanged and the scenario is an explicit `PENDING_REPLAY` entry; the host returns `07009`. Recorded in `docs/deferred.md` as resolved.
2. Uncaptured rules (scope note, no expectation): the `SubType` datetime/interval path (`SQL_DESC_DATETIME_INTERVAL_CODE`) is not captured because the host record model has no datetime-interval code; an explicit-descriptor RecNumber 0 (bookmark record) is not captured because the model has no bookmark record and bookmarks are off; and the HY021 consistency-check failure is not captured. All are recorded in `docs/deferred.md` for a later fixture if the architect wants them in this slice. The shared `SQL_DESC_DATA_PTR` type/length check (which this function will call when `DataPtr` is set) is defined and captured in `docs/test-specs/phase-5/sql-set-desc-field.md`; SQLSetDescRec reuses that helper.
