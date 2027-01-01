# SQLSetDescRec (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescrec-function?view=sql-server-ver17
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetdescfield-function?view=sql-server-ver17 (the type-field interdependency; fetched once for this follow-up)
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

### Consistency Checks

A consistency check is performed by the driver automatically whenever an application sets the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD. If any of the fields is inconsistent with other fields, **SQLSetDescRec** will return SQLSTATE HY021 (Inconsistent descriptor information).

Whenever an application sets the SQL\_DESC\_DATA\_PTR field of an APD, ARD, or IPD, the driver checks that the value of the SQL\_DESC\_TYPE field and the values applicable to that SQL\_DESC\_TYPE field are valid and consistent. This check is always performed when **SQLBindParameter** or **SQLBindCol** is called or when **SQLSetDescRec** is called for an APD, ARD, or IPD. This consistency check includes the following checks on descriptor fields:

- The SQL\_DESC\_TYPE field must be one of the valid ODBC C or SQL types or a driver-specific SQL type. The SQL\_DESC\_CONCISE\_TYPE field must be one of the valid ODBC C or SQL types or a driver-specific C or SQL type, including the concise datetime and interval types.
- If the SQL\_DESC\_TYPE record field is SQL\_DATETIME or SQL\_INTERVAL, the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field must be one of the valid datetime or interval codes. (See the description of the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field in [SQLSetDescField](sqlsetdescfield-function).)
- If the SQL\_DESC\_TYPE field indicates a numeric type, the SQL\_DESC\_PRECISION and SQL\_DESC\_SCALE fields are verified to be valid.
- If the SQL\_DESC\_CONCISE\_TYPE field is a time or timestamp data type, an interval type with a seconds component, or one of the interval data types with a time component, the SQL\_DESC\_PRECISION field is verified to be a valid seconds precision.
- If the SQL\_DESC\_CONCISE\_TYPE is an interval data type, the SQL\_DESC\_DATETIME\_INTERVAL\_PRECISION field is verified to be a valid interval leading precision value.

The SQL\_DESC\_DATA\_PTR field of an IPD is not normally set; however, an application can do so to force a consistency check of IPD fields. A consistency check cannot be performed on an IRD. The value that the SQL\_DESC\_DATA\_PTR field of the IPD is set to is not actually stored and cannot be retrieved by a call to **SQLGetDescField** or **SQLGetDescRec**; the setting is made only to force the consistency check.

### SQLSetDescField: SQL_DESC_TYPE / SQL_DESC_CONCISE_TYPE / SQL_DESC_DATETIME_INTERVAL_CODE interdependency

Verbatim from the SQLSetDescField page (fetched once for this follow-up; do not refetch).

**SQL\_DESC\_CONCISE\_TYPE [All]** This SQLSMALLINT header field specifies the concise data type for all data types, including the datetime and interval data types.

If SQL\_DESC\_CONCISE\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0.

**SQL\_DESC\_DATETIME\_INTERVAL\_CODE [All]** This SQLSMALLINT record field contains the subcode for the specific datetime or interval data type when the SQL\_DESC\_TYPE field is SQL\_DATETIME or SQL\_INTERVAL. This is true for both SQL and C data types. The code consists of the data type name with "CODE" substituted for either "TYPE" or "C\_TYPE" (for datetime types), or "CODE" substituted for "INTERVAL" or "C\_INTERVAL" (for interval types).

**SQL\_DESC\_TYPE [All]** This SQLSMALLINT record field specifies the concise SQL or C data type for all data types except datetime and interval data types. For the datetime and interval data types, this field specifies the verbose data type, which is SQL\_DATETIME or SQL\_INTERVAL.

If SQL\_DESC\_TYPE is set to a concise data type other than an interval or datetime data type, the SQL\_DESC\_CONCISE\_TYPE field is set to the same value and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to 0.

If SQL\_DESC\_TYPE is set to the verbose datetime or interval data type (SQL\_DATETIME or SQL\_INTERVAL) and the SQL\_DESC\_DATETIME\_INTERVAL\_CODE field is set to the appropriate subcode, the SQL\_DESC\_CONCISE TYPE field is set to the corresponding concise type. Trying to set SQL\_DESC\_TYPE to one of the concise datetime or interval types will return SQLSTATE HY021 (Inconsistent descriptor information).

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
- `set_desc_rec_datetime_subtype_timestamp` - Type SQL_DATETIME with SubType SQL_CODE_TIMESTAMP stores SubType as SQL_DESC_DATETIME_INTERVAL_CODE and derives SQL_DESC_CONCISE_TYPE; the record reads back TYPE 9, CONCISE_TYPE 93, DATETIME_INTERVAL_CODE 3, and OCTET_LENGTH 16.
- `set_desc_rec_interval_subtype` - Type SQL_INTERVAL with SubType SQL_CODE_YEAR stores SubType as SQL_DESC_DATETIME_INTERVAL_CODE and derives SQL_DESC_CONCISE_TYPE; the record reads back TYPE 10, CONCISE_TYPE 101 (SQL_INTERVAL_YEAR), DATETIME_INTERVAL_CODE 1, and OCTET_LENGTH 4.
- `set_desc_rec_implicit_ard_bookmark_rec_number` - record 0 on the implicit ARD with bookmarks off is captured as SQL_ERROR/07006; the reference's 07009 row does not list an implicit ARD record 0 and recommends SQL_ATTR_USE_BOOKMARKS first. The host now has the bookmark record model (task `9-bookmark-descriptor-record`) and accepts record 0 with SQL_SUCCESS, so the capture stays a documented deviation and the scenario stays `PENDING_REPLAY`.
- `set_desc_rec_explicit_bookmark_rec_number` - record 0 on an explicitly allocated application descriptor is captured as SQL_ERROR/07006; the reference exempts explicit application descriptors from the 07009 row. The host now accepts record 0 with SQL_SUCCESS, so the capture stays a documented deviation and the scenario stays `PENDING_REPLAY`. Only the return and SQLSTATE are captured (a failed write leaves the record contents undefined).
- `set_desc_rec_inconsistent_length` - SQL_C_SLONG with Length 2 accepts the write in the capture; the reference's consistency check returns HY021 (host rule; the implementation commit moves it to PENDING_REPLAY).
- `set_desc_rec_negative_length` - SQL_C_SLONG with a negative Length accepts the write in the capture; the reference's consistency check returns HY021 (host rule; the implementation commit moves it to PENDING_REPLAY).
- `set_desc_rec_ipd_inconsistent_length` - an IPD record with SQL_INTEGER and Length 2 accepts the forced DATA_PTR check in the capture; the reference returns HY021 (host rule; the implementation commit moves it to PENDING_REPLAY).
- `set_desc_rec_explicit_fixed_length_consistent` - SQL_C_SLONG with its four-byte Length passes the check on an explicit application descriptor; TYPE -16 and OCTET_LENGTH 4 read back.

## Follow-up rules (this slice; no capture)

This consistency-check follow-up freezes two record-path rules. Neither is capturable (SQLSRV32 cannot capture the type-validity half, and no capture covers the transition), so both are host-only oracles; see "Host-only coverage". This slice adds no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no baseline row, and no `docs/archive/deferred.md` change; the implementation is a separate follow-up task.

1. **The fixed-size consistency check uses the record's effective concise type.** A verbose `SQL_DESC_TYPE` (`SQL_DATETIME` 9 or `SQL_INTERVAL` 10) plus its `SQL_DESC_DATETIME_INTERVAL_CODE` derives `SQL_DESC_CONCISE_TYPE` (date/time/timestamp 91/92/93 for codes 1/2/3; interval codes 1-13 to 101-113). The fixed-size octet-length lookup must use that derived concise type on both the IPD SQL-type path and the application-descriptor C-type path. The host currently reads verbose `SQL_DATETIME` (9) as `SQL_DATE` (also 9) and verbose `SQL_INTERVAL` (10) as `SQL_TIME`, so an IPD `SQL_DATETIME`+code 3+Length 16 write and an `SQL_INTERVAL`+code 1+Length 4 write are wrongly `HY021`. Interval concise types have no fixed size in the host's list, so any non-negative length passes.

   | IPD write | Return |
   | --- | --- |
   | `SQL_DATETIME` / code 3 / Length 16 | SQL_SUCCESS |
   | `SQL_DATETIME` / code 1 / Length 6 | SQL_SUCCESS |
   | `SQL_DATETIME` / code 3 / Length 6 | HY021 |
   | `SQL_INTERVAL` / code 1 / Length 4 | SQL_SUCCESS |

2. **A non-datetime/non-interval `Type` clears `SQL_DESC_DATETIME_INTERVAL_CODE`.** The SQLSetDescField `SQL_DESC_TYPE` section (digest above) says setting `SQL_DESC_TYPE` to a concise type other than interval/datetime sets `SQL_DESC_CONCISE_TYPE` to the same value and `SQL_DESC_DATETIME_INTERVAL_CODE` to 0, and `SQLSetDescRec`'s `Type` sets `SQL_DESC_TYPE`. A record previously written as `SQL_DATETIME`/`SQL_INTERVAL` and then rewritten with a non-datetime `Type` must therefore read `SQL_DESC_DATETIME_INTERVAL_CODE` 0 (and `SQLGetDescRec` `SubTypePtr` 0), not the stale `SubType`. A direct `SQLSetDescField` write of `SQL_DESC_DATETIME_INTERVAL_CODE` still wins (the existing override behavior is unchanged). This is reference-backed, not host-defined; it supersedes conflict 2's "reference is silent" premise.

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
| `set_desc_rec_datetime_subtype_timestamp`: SET rec 1 Type SQL_DATETIME, SubType SQL_CODE_TIMESTAMP, Length 16, pointers buffer | SQL_SUCCESS | - | return |
| `set_desc_rec_datetime_subtype_timestamp`: GET COUNT, TYPE, CONCISE_TYPE, DATETIME_INTERVAL_CODE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 9, 93, 3, 16 |
| `set_desc_rec_interval_subtype`: SET rec 1 Type SQL_INTERVAL, SubType SQL_CODE_YEAR, Length 4, pointers buffer | SQL_SUCCESS | - | return |
| `set_desc_rec_interval_subtype`: GET COUNT, TYPE, CONCISE_TYPE, DATETIME_INTERVAL_CODE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 10, 101, 1, 4 |
| `set_desc_rec_implicit_ard_bookmark_rec_number`: SET ARD rec 0 Type SQL_C_CHAR, Length 32, pointers buffer | SQL_ERROR (captured; host SQL_SUCCESS) | 07006 | return, sql_state |
| `set_desc_rec_explicit_bookmark_rec_number`: SET desc rec 0 Type SQL_C_CHAR, Length 32, pointers buffer | SQL_ERROR (captured; host SQL_SUCCESS) | 07006 | return, sql_state |
| `set_desc_rec_inconsistent_length`: SET rec 1 Type SQL_C_SLONG, Length 2, pointers buffer | SQL_SUCCESS (capture; host HY021 after the check) | - | return, sql_state |
| `set_desc_rec_negative_length`: SET rec 1 Type SQL_C_SLONG, Length -1, pointers buffer | SQL_SUCCESS (capture; host HY021 after the check) | - | return, sql_state |
| `set_desc_rec_ipd_inconsistent_length`: SET IPD rec 1 Type SQL_INTEGER, Length 2, pointers buffer | SQL_SUCCESS (capture; host HY021 after the check) | - | return, sql_state |
| `set_desc_rec_explicit_fixed_length_consistent`: SET rec 1 Type SQL_C_SLONG, Length 4, pointers buffer; GET TYPE, OCTET_LENGTH | SQL_SUCCESS; SQL_SUCCESS | - | return; return, result; -16, 4 |

The two SubType rows are host expectations as well as captures: the record stores SubType in SQL_DESC_DATETIME_INTERVAL_CODE and derives SQL_DESC_CONCISE_TYPE from the verbose Type, so both replay green with TYPE 9/10, CONCISE_TYPE 93/101, DATETIME_INTERVAL_CODE 3/1, and OCTET_LENGTH 16/4.

Setup (non-asserted) steps: allocate ENV/DBC, connect, SQLAllocHandle(DESC), SQLAllocHandle(STMT), and the owning statement's SQLGetStmtAttr handle reads (`desc`, `ard`, `apd`, `ipd`, `ird`). The BindCol step in `set_desc_rec_ard_null_data_ptr_unbinds` is captured as an asserted binding step, matching the existing descriptor scenarios.

## Replay plan
- `DriverApi` method in `test-harness/src/lib.rs` (landed with the ANSI entrypoint; matches the capture helper in `ScenarioContext.cs`):
  - `set_desc_rec(&self, desc: SQLHDESC, rec: SQLSMALLINT, type_code: SQLSMALLINT, sub_type: SQLSMALLINT, length: SQLLEN, precision: SQLSMALLINT, scale: SQLSMALLINT, data_ptr: Option<SQLPOINTER>, string_length_ptr: Option<SQLPOINTER>, indicator_ptr: Option<SQLPOINTER>) -> SQLRETURN` - `None` passes a null pointer; present on both the library and DLL `DriverApi` impls.
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - `SQLSetDescRec` is in `SUPPORTED_CALLS` (landed with the ANSI entrypoint), so this follow-up needs no runner change.
  - Resolve `args.handle` through the existing handle names (`desc`, `ard`, `apd`, `ipd`, `ird`; `stmt`/`null` for the two dm probes).
  - `args.type` uses the existing `bind_target_type_code` symbol table; this follow-up records `SQL_C_CHAR`, `SQL_C_NUMERIC`, and `SQL_C_SLONG`, plus the numeric fallback `SQL_C(9)`/`SQL_C(10)` for the verbose `SQL_DATETIME`/`SQL_INTERVAL` types and `SQL_C(4)` for `SQL_INTEGER`, which `bind_target_type_code` parses. Pass `args.subType`, `args.length`, `args.precision`, and `args.scale` through.
  - `SQL_DESC_DATETIME_INTERVAL_CODE` is recorded as `FieldIdentifier(1007)`; the `field_identifier_code` numeric fallback passes it through.
  - Map `args.dataPtr`, `args.stringLengthPtr`, and `args.indicatorPtr` from `"buffer"` (a non-null anchor) or `"null"`, as the `SQLSetDescField` pointer arm does.
  - Read diagnostics from `SQL_HANDLE_DESC` on the descriptor handle, matching the capture.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `catalog_calls_are_known`, `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this spec changes: **none.** The SubType follow-up already landed, so `set_desc_rec_datetime_subtype_timestamp` and `set_desc_rec_interval_subtype` are golden. This consistency-check follow-up adds no scenario and leaves both sets below unchanged.
  - `set_desc_rec_implicit_apd_rec_zero` (unchanged): SQLSRV32 returns the captured `07006`; the host follows the reference and returns `07009`.
  - `set_desc_rec_implicit_ard_bookmark_rec_number` and `set_desc_rec_explicit_bookmark_rec_number` (reason revised, still pending; task `9-bookmark-descriptor-record`): the host now has the bookmark record model and accepts record 0 on the implicit ARD and the explicit application descriptor with `SQL_SUCCESS` (`docs/test-specs/phase-9/sql-fetch-scroll.md`). Both stay `PENDING_REPLAY` because the capture differs, and the captured step and `match` list are unchanged:
    - implicit ARD: `SQLSetDescRec(ard, 0, SQL_C_CHAR, 0, 32, 0, 0, buffer, buffer, buffer)` -> `SQL_ERROR`/`07006`, match `return`, `sql_state`; host `SQL_SUCCESS`.
    - explicit descriptor: `SQLSetDescRec(desc, 0, SQL_C_CHAR, 0, 32, 0, 0, buffer, buffer, buffer)` -> `SQL_ERROR`/`07006`, match `return`, `sql_state`; host `SQL_SUCCESS`.
  - `set_desc_rec_inconsistent_length`, `set_desc_rec_negative_length`, and `set_desc_rec_ipd_inconsistent_length` (unchanged since the consistency-check slice): SQLSRV32 accepts the writes; the host follows the reference and returns `HY021`.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome (unchanged by this slice):
  - golden (12): `set_desc_rec_ard_null_data_ptr_unbinds`, `set_desc_rec_datetime_subtype_timestamp`, `set_desc_rec_explicit_count_growth`, `set_desc_rec_explicit_fixed_length_consistent`, `set_desc_rec_explicit_numeric_precision_scale`, `set_desc_rec_explicit_record_round_trip`, `set_desc_rec_implicit_ard_round_trip`, `set_desc_rec_interval_subtype`, `set_desc_rec_ipd_bookmark_rec_number`, `set_desc_rec_ird_handle`, `set_desc_rec_negative_rec_number`, `set_desc_rec_null_pointers`.
  - explicit `PENDING_REPLAY` (6): `set_desc_rec_implicit_apd_rec_zero`, `set_desc_rec_implicit_ard_bookmark_rec_number`, `set_desc_rec_explicit_bookmark_rec_number`, `set_desc_rec_inconsistent_length`, `set_desc_rec_negative_length`, `set_desc_rec_ipd_inconsistent_length`; all six remain re-validated as still red.
  - never replayed (`portability: dm`, reference-only): `set_desc_rec_invalid_handle`, `set_desc_rec_wrong_handle_type`.
- This slice changes nothing in `test-harness/src/function_baselines.rs` (`REQUIRED_SCENARIOS`), `tools/sqlserver-baseline/Scenarios/`, or `test-data/expected/`. The two rule tables above are host-only oracles with no scenario row; the golden (12) and `PENDING_REPLAY` (6) sets are unaffected.

## Host-only coverage

These follow-ups cannot be captured: SQLSRV32 cannot capture the type-validity half, and no capture covers the transition. They are proven by host unit and ABI tests (the implementation is a separate follow-up task):

- Unit `set_desc_rec_ipd_verbose_datetime_fixed_length_uses_the_concise_type` in `sdk/src/odbc/descriptor.rs`: the four IPD cases in rule 1 (`SQL_DATETIME`/code 3/Length 16 and code 1/Length 6 succeed, code 3/Length 6 is `HY021`, `SQL_INTERVAL`/code 1/Length 4 succeeds).
- Unit `set_desc_rec_clears_datetime_interval_code_on_a_non_datetime_rewrite`: `SQL_DATETIME`+code 3 then a `SQL_C_CHAR` rewrite reads code 0 with `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE` `SQL_C_CHAR`; `SQL_INTERVAL`+code 1 then a `SQL_INTEGER` rewrite reads code 0. A direct `SQL_DESC_DATETIME_INTERVAL_CODE` write still wins (the existing override behavior).
- ABI `set_desc_rec_through_the_dll` (`sdk/abi-tests/tests/statement.rs`), extended: obtain the IPD via `SQLGetStmtAttr(SQL_ATTR_IMP_PARAM_DESC)`, write `SQL_DATETIME`+code 3+Length 16 => `SQL_SUCCESS` and read back `SQL_DESC_TYPE` 9 / `SQL_DESC_CONCISE_TYPE` 93 / `SQL_DESC_DATETIME_INTERVAL_CODE` 3 / `SQL_DESC_OCTET_LENGTH` 16; after the existing `SQL_INTERVAL` write, rewrite record 1 with `SQL_C_CHAR` and read back code 0, `SQL_DESC_TYPE`/`SQL_DESC_CONCISE_TYPE` `SQL_C_CHAR`, and `SQLGetDescRec` `SubTypePtr` 0.

## Conflicts / pending
1. `set_desc_rec_implicit_apd_rec_zero` (implicit APD RecNumber 0) - **resolved (architect, 2026-12-06; follow the reference).** The reference's 07009 row says RecNumber 0 on an implicitly allocated APD is `SQL_ERROR`/`07009` for every pointer combination, and an explicitly allocated application descriptor is not subject to this error. SQLSRV32 returns `SQL_ERROR`/`07006` for this write with non-null pointers and `SQL_SUCCESS` when all three pointers are null. The captured `07006` step is unchanged and the scenario is an explicit `PENDING_REPLAY` entry; the host returns `07009`. Recorded in `docs/archive/deferred.md` as resolved.
2. SubType datetime/interval - **resolved (SubType follow-up slice); the non-datetime rewrite is reference-backed (this consistency-check follow-up).** The reference's *SubType* rule sets SQL\_DESC\_DATETIME\_INTERVAL\_CODE for records whose type is SQL\_DATETIME or SQL\_INTERVAL, and the consistency check requires SQL\_DESC\_CONCISE\_TYPE to be a valid concise datetime or interval type. The host stores SubType as SQL\_DESC\_DATETIME\_INTERVAL\_CODE and derives SQL\_DESC\_CONCISE\_TYPE from the verbose Type (SQL\_DATETIME + SQL\_CODE\_TIMESTAMP -> 93; SQL\_INTERVAL + SQL\_CODE\_YEAR -> 101), matching both captures: TYPE 9/10, CONCISE_TYPE 93/101, DATETIME_INTERVAL_CODE 3/1, OCTET_LENGTH 16/4. Both scenarios are golden with no deviation. A non-datetime/non-interval `Type` rewrite clears SQL\_DESC\_DATETIME\_INTERVAL\_CODE (and `SQLGetDescRec` `SubTypePtr`) to 0; the earlier "reference is silent" premise is superseded by the SQL\_DESC\_TYPE section of SQLSetDescField (digest above), so this is reference-backed, not host-defined. The datetime/interval-code, numeric precision/scale, and seconds-precision consistency bullets are implemented in the shared value core (2026-12-12 resolution); only the interval leading-precision bullet remains deferred (conflict 4).
3. Bookmark record 0 (captured; deviation, model implemented 2026-12-15): the implicit ARD and the explicitly allocated application descriptor both return the captured `SQL_ERROR`/`07006`. The reference lists record 0 for an implicit APD and the IPD in its 07009 row, does not list an implicit ARD, and explicitly exempts an explicitly allocated application descriptor from 07009; it recommends setting SQL_ATTR_USE_BOOKMARKS first but makes it non-mandatory and leaves the bookmarks-off outcome to the driver. Task `9-bookmark-descriptor-record` implements the bookmark record model: the implicit ARD and the explicit application descriptor accept record 0 with `SQL_SUCCESS` (writable and readable; `SQL_DESC_COUNT` unchanged), while APD/IPD record 0 stay `07009` and an IRD record 0 write stays `HY016`. The capture is the documented deviation, and both scenarios stay explicit `PENDING_REPLAY` entries (the recorded `07006` is never the host expectation). The frozen record shape and the host-only tests are in `docs/test-specs/phase-9/sql-fetch-scroll.md`.
4. HY021 through `SQLSetDescRec` (captured; host follows the reference): SQLSRV32 accepts the inconsistent explicit `SQL_C_SLONG`/Length 2, the negative Length, and the inconsistent IPD `SQL_INTEGER`/Length 2 writes with `SQL_SUCCESS`, as it did for the `SQLSetDescField` `DATA_PTR` write. The reference's consistency check returns `HY021`, so the host expectation is `HY021` and the three captures are the documented deviation; the implementation commit moves them from the golden array to `PENDING_REPLAY`. The shared type/octet-length check is defined in `docs/test-specs/phase-5/sql-set-desc-field.md`; this slice reuses the helper. The datetime/interval-code, numeric precision/scale, and seconds-precision bullets are implemented in the shared value core (2026-12-12 resolution). Only the interval leading-precision bullet remains deferred: identifier 26 is the SQL\_DESC\_ROWS\_PROCESSED\_PTR header, no record stores a leading precision, and `SQLSetDescRec` has no such argument.
