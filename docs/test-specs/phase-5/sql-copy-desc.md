# SQLCopyDesc (Phase 5)

## Reference
- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcopydesc-function?view=sql-server-ver17
- Descriptor model: `docs/adr/0006-descriptor-field-api.md` (sections 1 and 3)
- Read path: `docs/test-specs/phase-5/sql-get-desc-field.md`
- Write path: `docs/test-specs/phase-5/sql-set-desc-field.md`

## Reference digest
Verbatim from the page above (fetched once; do not refetch this session).

### Syntax

```cpp
SQLRETURN SQLCopyDesc(
     SQLHDESC     SourceDescHandle,
     SQLHDESC     TargetDescHandle);
```

### Argument rules

*SourceDescHandle* [Input] Source descriptor handle.

*TargetDescHandle* [Input] Target descriptor handle. The *TargetDescHandle* argument can be a handle to an application descriptor or an IPD. *TargetDescHandle* cannot be set to a handle to an IRD, or **SQLCopyDesc** will return SQLSTATE HY016 (Cannot modify an implementation row descriptor).

### Returns

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

### Diagnostics (SQLSTATE)

When **SQLCopyDesc** returns SQL_ERROR or SQL_SUCCESS_WITH_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL_HANDLE_DESC and a *Handle* of *TargetDescHandle*. If an invalid *SourceDescHandle* was passed in the call, SQL_INVALID_HANDLE will be returned but no SQLSTATE will be returned. The following table lists the SQLSTATE values commonly returned by **SQLCopyDesc** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL_ERROR, unless noted otherwise.

When an error is returned, the call to **SQLCopyDesc** is immediately aborted, and the contents of the fields in the *TargetDescHandle* descriptor are undefined.

Because **SQLCopyDesc** may be implemented by calling **SQLGetDescField** and **SQLSetDescField**, **SQLCopyDesc** may return SQLSTATEs returned by **SQLGetDescField** or **SQLSetDescField**.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate the memory required to support execution or completion of the function. |
| HY007 | Associated statement is not prepared | *SourceDescHandle* was associated with an IRD, and the associated statement handle was not in the prepared or executed state. |
| HY010 | Function sequence error | (DM) The descriptor handle in *SourceDescHandle* or *TargetDescHandle* was associated with a *StatementHandle* for which an asynchronously executing function (not this one) was called and was still executing when this function was called. (DM) The descriptor handle in *SourceDescHandle* or *TargetDescHandle* was associated with a *StatementHandle* for which **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. (DM) An asynchronously executing function was called for the connection handle that is associated with the *SourceDescHandle* or *TargetDescHandle*. This asynchronous function was still executing when the **SQLCopyDesc** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for one of the statement handles associated with the *SourceDescHandle* or *TargetDescHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY016 | Cannot modify an implementation row descriptor | *TargetDescHandle* was associated with an IRD. |
| HY021 | Inconsistent descriptor information | The descriptor information checked during a consistency check was not consistent. For more information, see "Consistency Checks" in **SQLSetDescField**. |
| HY092 | Invalid attribute/option identifier | The call to **SQLCopyDesc** prompted a call to **SQLSetDescField**, but *\*ValuePtr* was not valid for the *FieldIdentifier* argument on *TargetDescHandle*. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *SourceDescHandle* or *TargetDescHandle* does not support the function. |

### Comments

A call to **SQLCopyDesc** copies the fields of the source descriptor handle to the target descriptor handle. Fields can be copied only to an application descriptor or an IPD, but not to an IRD. Fields can be copied from either an application or an implementation descriptor.

Fields can be copied from an IRD only if the statement handle is in the prepared or executed state; otherwise, the function returns SQLSTATE HY007 (Associated statement is not prepared).

Fields can be copied from an IPD whether or not a statement has been prepared. If a SQL statement with dynamic parameters has been prepared and automatic population of the IPD is supported and enabled, then the IPD is populated by the driver. When **SQLCopyDesc** is called with the IPD as the *SourceDescHandle*, the populated fields are copied. If the IPD is not populated by the driver, the contents of the fields originally in the IPD are copied.

All fields of the descriptor, except SQL_DESC_ALLOC_TYPE (which specifies whether the descriptor handle was automatically or explicitly allocated), are copied, whether or not the field is defined for the destination descriptor. Copied fields overwrite the existing fields.

The driver copies all descriptor fields if the *SourceDescHandle* and *TargetDescHandle* arguments are associated with the same driver, even if the drivers are on two different connections or environments. If the *SourceDescHandle* and *TargetDescHandle* arguments are associated with different drivers, the Driver Manager copies ODBC-defined fields, but does not copy driver-defined fields or fields that are not defined by ODBC for the type of descriptor.

The call to **SQLCopyDesc** is aborted immediately if an error occurs.

When the SQL_DESC_DATA_PTR field is copied, a consistency check is performed on the target descriptor. If the consistency check fails, SQLSTATE HY021 (Inconsistent descriptor information) is returned and the call to **SQLCopyDesc** is immediately aborted. For more information on consistency checks, see "Consistency Checks" in [SQLSetDescRec Function](sqlsetdescrec-function).

Descriptor handles can be copied across connections even if the connections are under different environments. If the Driver Manager detects that the source and the destination descriptor handles do not belong to the same connection and the two connections belong to separate drivers, it implements **SQLCopyDesc** by performing a field-by-field copy using **SQLGetDescField** and **SQLSetDescField**.

When **SQLCopyDesc** is called with a *SourceDescHandle* on one driver and a *TargetDescHandle* on another driver, the error queue of the *SourceDescHandle* is cleared. This occurs because **SQLCopyDesc** in this case is implemented by calls to **SQLGetDescField** and **SQLSetDescField**.

### Copying Rows Between Tables

Verbatim, and relevant because it defines execution after an ARD-to-APD copy:

An application may copy data from one table to another without copying the data at the application level. To do this, the application binds the same data buffers and descriptor information to a statement that fetches the data and the statement that inserts the data into a copy. This can be accomplished either by sharing an application descriptor (binding an explicitly allocated descriptor as both the ARD to one statement and the APD in another) or by using **SQLCopyDesc** to copy the bindings between the ARD and the APD of the two statements. If the statements are on different connections, **SQLCopyDesc** must be used. In addition, **SQLCopyDesc** has to be called to copy the bindings between the IRD and the IPD of the two statements. When copying across statements on the same connection, the SQL_ACTIVE_STATEMENTS information type returned by the driver for a call to **SQLGetInfo** must be greater than 1 for this operation to succeed. (This is not the case when copying across connections.)

Excerpt from the page's Code Example (the copy/execute steps; `hstmt0` fetches, `hstmt1` inserts):

```cpp
SQLCopyDesc(hArd0, hApd1);
SQLCopyDesc(hIrd0, hIpd1);
...
SQLPrepare(hstmt1, "INSERT INTO PARTS_COPY VALUES (?, ?, ?)", SQL_NTS);
...
SQLExecute(hstmt1);
```

The page therefore defines the use case (a copied ARD binding is used by
`SQLExecute`), but it does not define how the copied record's fields materialize
into executable parameter state. The host rule below fills that gap and is
driver-defined; the capture is the oracle for what SQL Server accepts.

### Companion rules

- The reference defines no `SQLCopyDescW`: the function takes only two handle arguments, so there is no wide form (D18, one function per branch).
- The target IRD rejection, the source IRD HY007 precondition, the "all fields except SQL_DESC_ALLOC_TYPE" copy rule, the same-driver full-field copy, and the DATA_PTR consistency check are the behavior captured below.

## Host rule: target `SQL_DESC_DATA_PTR` consistency check (`HY021`)

The Comments sentence is normative: copying `SQL_DESC_DATA_PTR` performs a
consistency check on the *target* descriptor; a failure is
`SQL_ERROR`/`HY021`, the call is immediately aborted, and the target contents
are undefined. The copy reuses `Descriptor::check_data_ptr_record` from the
`SQLSetDescField` slice (`docs/test-specs/phase-5/sql-set-desc-field.md`).

- **Fires** for each copied record whose effective `SQL_DESC_DATA_PTR` is
  present. The check runs on the target record, using the target descriptor's
  kind. A record with no effective `DATA_PTR` runs no check (the IRD copies and
  the IPD copies below).
- **Precedence.** The existing gates stay first: an IRD target is `HY016`
  before any copy, and a source IRD whose statement is not prepared or
  executed is `HY007`.
- **Target rule.** An explicitly allocated application descriptor, an ARD, or
  an APD target uses the C-type rule: the declared type must be a valid C type
  with a matching fixed length. An IPD target uses the SQL-type rule: the
  declared type must be a valid SQL type with a matching fixed length. An IRD
  target never reaches the check (`HY016`).
- **Failure.** `SQL_ERROR`/`HY021`, diagnostics post on the target descriptor,
  and no scenario reads the target afterwards.
- **Not copied.** `SQL_DESC_ALLOC_TYPE` is still excluded, as the reference
  requires.

## Host rule: a copied record becomes an executable parameter binding

Architect-settled, recorded verbatim. The copy of an executable binding is
driver-defined because the reference page describes the row-to-parameter use
case but not how a copied record materializes as a parameter.

- Copying into an APD target (the implicit APD or an explicit descriptor
  associated as SQL_ATTR_APP_PARAM_DESC): each copied record that presents both
  SQL_DESC_DATA_PTR and SQL_DESC_INDICATOR_PTR (both non-null) becomes an
  executable SQL_PARAM_INPUT parameter binding. Its C-side fields come from the
  copied record: SQL_DESC_CONCISE_TYPE (C type), SQL_DESC_DATA_PTR,
  SQL_DESC_OCTET_LENGTH (buffer length), SQL_DESC_INDICATOR_PTR.
- The SQL-side fields are the IPD state, which a copy to the APD does not
  touch: when the target APD record already had a parameter binding
  (SQLBindParameter ran before the copy), its parameter SQL type, parameter
  kind, ColumnSize, and DecimalDigits are retained; otherwise they default to
  the copied effective SQL_DESC_TYPE (the source record's type),
  SQL_PARAM_INPUT, 0, and 0.
- A record with no DATA_PTR or no INDICATOR_PTR materializes nothing (it stays
  field state; no consistency check runs for it, per the existing no-DATA_PTR
  rule). The HY016/HY007/HY021 gates are unchanged and precede
  materialization. No wire change: execution already sends `repeated
  Parameter`.

## Scenarios

- `copy_desc_explicit_to_explicit_round_trip` - header and record 1 fields copied from one explicit descriptor to another overwrite the pre-set target values; the target keeps SQL_DESC_ALLOC_TYPE SQL_DESC_ALLOC_USER (2).
- `copy_desc_ard_to_apd` - the SQLBindCol-populated ARD record copies to the APD of the same statement.
- `copy_desc_ird_to_ipd_after_execute` - the executed statement's populated IRD copies to its IPD; record 1 carries the result column's SQL type and octet length.
- `copy_desc_ard_to_explicit_descriptor` - an explicitly allocated application descriptor is a valid copy target for the implicit ARD.
- `copy_desc_source_ird_before_prepare` - a source IRD whose statement was never prepared or executed is HY007; the call aborts and no target field is read.
- `copy_desc_source_ird_after_prepare` - a prepared statement's IRD can be copied to an explicit descriptor.
- `copy_desc_source_ipd_before_prepare` - an IPD can be copied whether or not the statement is prepared; the SQLBindParameter-populated source IPD reaches a second statement's IPD.
- `copy_desc_target_ird` - an IRD cannot be a copy target: HY016; the aborted call's target contents are undefined, so no field is read.
- `copy_desc_null_source` - a null source descriptor handle is SQL_INVALID_HANDLE with no SQLSTATE (Driver Manager).
- `copy_desc_null_target` - a null target descriptor handle is SQL_INVALID_HANDLE (Driver Manager).
- `copy_desc_wrong_handle_type` - a statement handle passed as the source SQLHDESC is SQL_INVALID_HANDLE (Driver Manager).
- `copy_desc_stale_source` - a freed descriptor handle used as the source is SQL_INVALID_HANDLE (Driver Manager).
- `copy_desc_stale_target` - a freed descriptor handle used as the target is SQL_INVALID_HANDLE (Driver Manager).
- `copy_desc_apd_to_ipd_data_ptr_inconsistent` - an APD record with `SQL_C_SLONG` (-16), `OCTET_LENGTH` 4, and `DATA_PTR` is valid as a C record but not as an IPD SQL record; the capture accepts the copy and copies the fields, while the reference's target check returns HY021 (conflict 7).
- `copy_desc_apd_to_ipd_data_ptr_consistent` - the same cross-kind copy with `SQL_C_BIT` (-7, also `SQL_BIT`) and `OCTET_LENGTH` 1 is valid in both roles and passes the target check without over-triggering.
- `copy_desc_ard_to_apd_executes_parameter` - the reference's row-to-parameter use case: stmt2's ARD fetches customer ids into its buffers (third fetch value 3), the copy to stmt1's APD makes that buffer the executable input, and `SQLExecute` + `SQLGetData` return `Carol` rather than the pre-copy `SQLBindParameter` value 1.

## Expected outcomes
`result` is compared exactly by `step_matches`: `{"value": n}`, `{"set": bool}`, `{"text": "...", "stringLength": n}`, `{"handle": "non-null"|"null"}`. Every captured `SQLCopyDesc` step matches `return` and `sql_state`; a success step's `sql_state` is null (no diagnostic), and error steps assert the reported `sql_state` and read no target field.

| Call | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| `copy_desc_explicit_to_explicit_round_trip`: SQLCopyDesc(src, dst) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_explicit_to_explicit_round_trip`: GET ALLOC_TYPE, COUNT, ARRAY_SIZE, BIND_TYPE | SQL_SUCCESS | - | return, result; 2, 2, 4, 0 |
| `copy_desc_explicit_to_explicit_round_trip`: GET ARRAY_STATUS_PTR, BIND_OFFSET_PTR | SQL_SUCCESS | - | return, result; set true (x2) |
| `copy_desc_explicit_to_explicit_round_trip`: GET record 1 CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 1, 32 |
| `copy_desc_explicit_to_explicit_round_trip`: GET record 1 DATA/INDICATOR/OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; set true (x3) |
| `copy_desc_ard_to_apd`: SQLCopyDesc(ard, apd) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_ard_to_apd`: GET APD COUNT, CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 1, 1, 32 |
| `copy_desc_ard_to_apd`: GET APD DATA/INDICATOR/OCTET_LENGTH_PTR | SQL_SUCCESS | - | return, result; set true (x3) |
| `copy_desc_ird_to_ipd_after_execute`: SQLCopyDesc(ird, ipd) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_ird_to_ipd_after_execute`: GET IPD COUNT, CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, -9, -9, 128 |
| `copy_desc_ard_to_explicit_descriptor`: SQLCopyDesc(ard, desc) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_ard_to_explicit_descriptor`: GET target COUNT, CONCISE_TYPE, OCTET_LENGTH | SQL_SUCCESS | - | return, result; 1, 1, 32 |
| `copy_desc_source_ird_before_prepare`: SQLCopyDesc(ird, desc) | SQL_ERROR | HY007 | return, sql_state |
| `copy_desc_source_ird_after_prepare`: SQLCopyDesc(ird, desc) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_source_ird_after_prepare`: GET target COUNT, CONCISE_TYPE, TYPE | SQL_SUCCESS | - | return, result; 1, -9, -9 |
| `copy_desc_source_ipd_before_prepare`: SQLCopyDesc(ipd, ipd2) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_source_ipd_before_prepare`: GET target IPD COUNT, record 1 PARAMETER_TYPE | SQL_SUCCESS | - | return, result; 1, 1 |
| `copy_desc_target_ird`: SQLCopyDesc(desc, ird) | SQL_ERROR | HY016 | return, sql_state |
| `copy_desc_null_source`: SQLCopyDesc(null, desc) | SQL_INVALID_HANDLE | - | return, sql_state (null) |
| `copy_desc_null_target`: SQLCopyDesc(desc, null) | SQL_INVALID_HANDLE | - | return, sql_state (null) |
| `copy_desc_wrong_handle_type`: SQLCopyDesc(stmt, desc) | SQL_INVALID_HANDLE | - | return, sql_state (null) |
| `copy_desc_stale_source`: SQLCopyDesc(stale, dst) | SQL_INVALID_HANDLE | - | return, sql_state (null) |
| `copy_desc_stale_target`: SQLCopyDesc(src, stale) | SQL_INVALID_HANDLE | - | return, sql_state (null) |
| `copy_desc_apd_to_ipd_data_ptr_inconsistent`: SET APD rec 1 CONCISE_TYPE -16, OCTET_LENGTH 4, DATA_PTR buffer; SQLCopyDesc(apd, ipd); GET IPD rec 1 CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS (x7, capture) | - | return (x3); return, sql_state (null); return, result; -16, -16, 4 |
| `copy_desc_apd_to_ipd_data_ptr_consistent`: SET APD rec 1 CONCISE_TYPE -7, OCTET_LENGTH 1, DATA_PTR buffer; SQLCopyDesc(apd, ipd); GET IPD rec 1 CONCISE_TYPE, TYPE, OCTET_LENGTH | SQL_SUCCESS (x7) | - | return (x3); return, sql_state (null); return, result; -7, -7, 1 |
| `copy_desc_ard_to_apd_executes_parameter`: SQLBindCol(stmt2, 1, SQL_C_SLONG) | SQL_SUCCESS | - | return |
| `copy_desc_ard_to_apd_executes_parameter`: SQLFetch(stmt2) x3 | SQL_SUCCESS (x3) | - | return, result; hex `01000000`, `02000000`, `03000000`; indicator 4 |
| `copy_desc_ard_to_apd_executes_parameter`: SQLCopyDesc(ard2, apd) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_ard_to_apd_executes_parameter`: SQLExecute(stmt) | SQL_SUCCESS | - | return, sql_state (null) |
| `copy_desc_ard_to_apd_executes_parameter`: SQLGetData(stmt, 1, SQL_C_CHAR) | SQL_SUCCESS | - | return, result; text "Carol", indicator 5 |

The APD-to-IPD mismatch row records the capture (`SQL_SUCCESS`); the host rule
returns `SQL_ERROR`/`HY021` (conflict 7), so after implementation the scenario
is the documented deviation and moves to `PENDING_REPLAY`. The consistent row
and every pre-existing row match the reference.

Setup (non-asserted) steps: allocate ENV/DBC/STM/extra STM; connect; SQLAllocHandle(DESC) for the explicit source/target; SQLSetDescField to seed the explicit source, the APD record, and pre-set the target; SQLBindCol; SQLBindParameter; SQLPrepare / SQLExecDirect; the owning statement's SQLGetStmtAttr descriptor reads; SQLFreeHandle(DESC) for the stale probes. Setup return codes are skipped by `step_matches`; the `SQLSetDescField` calls that build the APD records are asserted `SQL_SUCCESS` because their writes are individually consistent. `copy_desc_ard_to_apd_executes_parameter` also makes its SQLExecDirect (stmt2), SQLCloseCursor(stmt2), SQLPrepare (stmt), SQLBindParameter (seeded with value 1), the two SQLGetStmtAttr descriptor reads, and the post-execute SQLFetch (stmt) setup steps; the three SQLFetch (stmt2) calls, the SQLBindCol, the SQLCopyDesc, the SQLExecute, and the SQLGetData are asserted.

## Replay plan
- `DriverApi` methods needed in `test-harness/src/lib.rs`:
  - `copy_desc(&self, source: SQLHDESC, target: SQLHDESC) -> SQLRETURN` - calls SQLCopyDesc with the two handles. Implement it on both `DriverApi` impls (library and DLL).
- Replay runner mapping in `test-harness/src/function_baseline_replay.rs`:
  - `SQLCopyDesc` is already in `SUPPORTED_CALLS`; the two new scenarios need no new `DriverApi` method.
  - The `SQLCopyDesc` arm resolves `args.source` and `args.target` through the existing `handle()` names. The new scenarios use the already-known `apd` and `ipd` names, call `copy_desc`, and read diagnostics from `SQL_HANDLE_DESC` on the target. The `stale` source/target scenarios are `portability: dm` and are never replayed, so their freed handle names need no runner state.
  - `copy_desc_ard_to_apd_executes_parameter` adds one new handle name, **`ard2`** (the stmt2 ARD output of the `SQLGetStmtAttr` step): `ReplayState` gains an `ard2` field, `handle()` resolves `"ard2"`, and `remember_descriptor` stores the `"ard2"` output. The `SQLFetch` arm now resolves the step's `handle` argument instead of hard-coding `state.stmt`, because the three asserted fetches run on `stmt2`.
- Replay test location and scenario filter: `test-harness/tests/function_baseline_replay.rs::function_baselines_replay_against_the_mock` (mock sidecar) plus the in-module tests `every_flex_portable_scenario_is_replayed_or_pending`, `pending_entries_name_real_flex_portable_scenarios`, and `replayable_scenarios_are_the_expected_set`. Run `cargo test -p flex-odbc-test-harness -- --test-threads=1`.
- `PENDING_REPLAY` entries this fixture commit adds or removes: **adds `copy_desc_ard_to_apd_executes_parameter`** with the reason "the copied ARD binding is not yet an executable parameter: SQLExecute sends 0 parameters for 1 marker (07002); the implementation commit materializes the copied record and moves this to the golden array". The two previously added scenarios (`copy_desc_apd_to_ipd_data_ptr_inconsistent` and `copy_desc_apd_to_ipd_data_ptr_consistent`) keep their fixture-commit classification. In the implementation commit, `copy_desc_ard_to_apd_executes_parameter` must leave `PENDING_REPLAY` and join the sorted golden array in `replayable_scenarios_are_the_expected_set`, and `copy_desc_apd_to_ipd_data_ptr_inconsistent` must move from that golden array to an explicit `PENDING_REPLAY` entry with the conflict-7 reason (the capture is `SQL_SUCCESS`; the host returns `HY021`). `copy_desc_apd_to_ipd_data_ptr_consistent` stays in the golden array.
- Assertions: `step_matches` (exact `result` JSON, exact return code, exact SQLSTATE when matched). Never drop a `match` field to make a deviation pass.
- Per-scenario outcome:
  - golden/green now (10): the pre-existing 8 flex/portable (`copy_desc_explicit_to_explicit_round_trip`, `copy_desc_ard_to_apd`, `copy_desc_ird_to_ipd_after_execute`, `copy_desc_ard_to_explicit_descriptor`, `copy_desc_source_ird_before_prepare`, `copy_desc_source_ird_after_prepare`, `copy_desc_source_ipd_before_prepare`, `copy_desc_target_ird`) plus `copy_desc_apd_to_ipd_data_ptr_inconsistent` (green now because the host has no copy check; the implementation commit moves it to `PENDING_REPLAY`) and `copy_desc_apd_to_ipd_data_ptr_consistent`.
  - pending at this fixture commit (1): `copy_desc_ard_to_apd_executes_parameter` is in `PENDING_REPLAY` because `SQLExecute` sends 0 parameters for its one marker (`07002`); the implementation commit moves it to the golden array.
  - never replayed (`portability: dm`, reference-only): `copy_desc_null_source`, `copy_desc_null_target`, `copy_desc_wrong_handle_type`, `copy_desc_stale_source`, `copy_desc_stale_target`.

## Conflicts / pending
All 16 captured scenarios are recorded below. Fifteen match the reference
digest; one cross-kind mismatch is the documented capture deviation (item 7),
and item 8 records a capture-shape adjustment plus the driver-defined
execution mapping.

1. `copy_desc_source_ird_before_prepare` - SQL_ERROR/HY007, as the Returns/Comments require for an IRD whose statement was not prepared or executed. The SQLSTATE diagnostic comes from the Driver Manager; only `return` and `sql_state` are matched.
2. `copy_desc_target_ird` - SQL_ERROR/HY016, as the *TargetDescHandle* rule requires. The aborted call reads no target field.
3. Invalid handles - SQL_INVALID_HANDLE with no SQLSTATE for a null source, null target, wrong-type (statement) source, and a freed source or target descriptor handle. The reference's "no SQLSTATE" sentence names the source; the capture shows it for both handles, and only `return`/`sql_state` (null) are asserted.
4. The SQLSetDescField capture deviations (IPD `SQL_DESC_NAME` HY092, IRD `SQL_DESC_ROWS_PROCESSED_PTR` HY016) do not surface here: no copy scenario addresses those fields, and the copies are accepted. A later scenario that copies one of them is out of scope for this function.
5. `SQL_DESC_ALLOC_TYPE` is not copied: the target explicit descriptor still reports SQL_DESC_ALLOC_USER (2) after the copy, matching "All fields ... except SQL_DESC_ALLOC_TYPE ... are copied".
6. ANSI only - the reference defines no wide form; `SQLCopyDesc` takes only two handles, so there is no `SQLCopyDescW` and no W scenario (D18).
7. `copy_desc_apd_to_ipd_data_ptr_inconsistent` (`SQL_DESC_DATA_PTR` target consistency check) - **resolved, follow the reference; capture is the documented deviation.** The reference says copying `SQL_DESC_DATA_PTR` performs a consistency check on the target descriptor, returns `SQL_ERROR`/`HY021` on a mismatch, and immediately aborts the copy. The target's kind decides the rule: an IRD target is already `HY016`, an explicitly allocated application descriptor uses the C-type rule, and an IPD requires a valid SQL type and a matching fixed length. Copying an APD record with `SQL_C_SLONG` (-16, 4-byte fixed, `OCTET_LENGTH` 4, `DATA_PTR` set) into an IPD is therefore inconsistent on the target because -16 is not a valid SQL type. SQLSRV32 accepts the copy with `SQL_SUCCESS` and leaves the IPD with `CONCISE_TYPE`/`TYPE` -16 and `OCTET_LENGTH` 4; the host returns `HY021` and aborts. The scenario is in the golden array in the fixture commit (the host has no copy check yet) and moves to explicit `PENDING_REPLAY` in the implementation commit. The clean positive is `copy_desc_apd_to_ipd_data_ptr_consistent`: `SQL_C_BIT` (-7, also `SQL_BIT`) with `OCTET_LENGTH` 1 is valid in both roles, so the target check passes. The target IRD `HY016` and source IRD `HY007` gates precede the check, and `SQL_DESC_ALLOC_TYPE` is still not copied. Recorded in `docs/deferred.md`.
8. `copy_desc_ard_to_apd_executes_parameter` - **capture outcome and shape.** The reference's *Copying Rows Between Tables* section and code example do define the row-to-parameter use case (copy an ARD binding to an APD, then `SQLExecute`), but not how the copied record becomes executable parameter state; that mapping is driver-defined and follows the host rule above. Captured: `SQLCopyDesc(ard2, apd)` = `SQL_SUCCESS`, `SQLExecute(stmt)` = `SQL_SUCCESS`, and `SQLGetData(stmt, 1, SQL_C_CHAR)` = `SQL_SUCCESS`/`"Carol"` (indicator 5) after the third stmt2 fetch wrote `03000000` with indicator 4. The pre-copy `SQLBindParameter` buffer held 1, so the result proves the copied buffer drove execution. Two capture-shape adjustments were needed and are recorded, not hidden: (a) SQLSRV32 has one active statement per connection (no MARS) and returned `HY000` "Connection is busy with results for another hstmt" when `SQLExecute` ran with stmt2's cursor still open, so the captured shape closes stmt2's cursor first (`SQLCloseCursor`, which leaves the ARD binding and fetched buffer intact); (b) `SQLGetData` needs a positioned row, so a `SQLFetch(stmt)` precedes it. Both are setup steps. At this fixture commit the host does not materialize the copied binding, so replay fails at `SQLExecute` (0 parameters for 1 marker, `07002`) and the scenario is an explicit `PENDING_REPLAY` entry; the implementation commit moves it to the golden array.

