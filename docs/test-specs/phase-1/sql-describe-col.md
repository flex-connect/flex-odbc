# SQLDescribeCol (Phase 1)

This spec covers `SQLDescribeCol`, the second Phase 1 metadata function
(ADR 0003 section 6, Sequencing step 2). It reads the statement's implementation
row descriptor (IRD) and reports one column's name, concise SQL type, column
size, decimal digits, and nullability; it is host-local and does not cross the
transport. The behavior is captured from `odbc32.dll` (the Windows Driver
Manager) against the SQL Server driver (`SQLSRV32.DLL` 10.00.26100, DBMS
16.00.4245); the fixture asserts the descriptor values that the eight
pre-existing `describe_col_*` scenarios recorded but did not match, and appends
eleven reference-defined scenarios (nine flex/portable plus two DM-screened). No flex-odbc implementation exists yet; every
outcome below is the captured SQL Server / Driver Manager behavior.

An argument-screen follow-up fixture adds two DM-reference-only scenarios,
`describe_col_negative_buffer_length` and `describe_col_null_outputs`, after
`describe_col_after_free_stmt_drop`. Both are `replay: "flex"`,
`portability: "dm"` and never replay: they record that the Windows Driver
Manager screens a negative `BufferLength` as `HY090` and returns `SQL_SUCCESS`
when each output pointer is passed as null in turn. The fixture updates
`function-baselines.json` by insertion only; no existing record changes. A full
`functions --no-load` run remains blocked by the pre-existing
process-accumulation native fault documented for `copy_desc_stale_target`; the
new records were captured with the tool's documented `--capture` merge mode.

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldescribecol-function?view=sql-server-ver17
- [Column Size, Decimal Digits, Transfer Octet Length, and Display Size](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/column-size-decimal-digits-transfer-octet-length-and-display-size?view=sql-server-ver17)
- Related: [SQLNumResultCols](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlnumresultcols-function?view=sql-server-ver17),
  [SQLColAttribute](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcolattribute-function?view=sql-server-ver17),
  [SQLDisconnect](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldisconnect-function?view=sql-server-ver17),
  [SQLCloseCursor](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlclosecursor-function?view=sql-server-ver17),
  [SQLFreeStmt](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreestmt-function?view=sql-server-ver17)

Signature:

```c
SQLRETURN SQLDescribeCol(
     SQLHSTMT       StatementHandle,
     SQLUSMALLINT   ColumnNumber,
     SQLCHAR *      ColumnName,
     SQLSMALLINT    BufferLength,
     SQLSMALLINT *  NameLengthPtr,
     SQLSMALLINT *  DataTypePtr,
     SQLULEN *      ColumnSizePtr,
     SQLSMALLINT *  DecimalDigitsPtr,
     SQLSMALLINT *  NullablePtr);
```

## Semantics from the reference

- `ColumnNumber` starts at 1 and may be 0 to describe the bookmark column. With
  `SQL_ATTR_USE_BOOKMARKS` off (the default) a 0 is `07009` (invalid descriptor
  index); a value greater than the result column count is also `07009`.
- `ColumnName` is read from `SQL_DESC_NAME`; an unnamed or unknown column
  returns an empty string. If `ColumnName` is NULL, no name is returned but
  `NameLengthPtr` still receives the total length. `BufferLength` counts
  characters in the active code page (bytes for the ANSI entrypoint).
  `NameLengthPtr` is the untruncated length; if it is greater than or equal to
  `BufferLength` the name is truncated to `BufferLength` - 1 characters and the
  call is `SQL_SUCCESS_WITH_INFO`/`01004`.
- `DataTypePtr` is `SQL_DESC_CONCISE_TYPE` (the ODBC 3.x `SQL_TYPE_*` values for
  date/time/timestamp). `ColumnSizePtr` is the column size in characters from
  the IRD, and `DecimalDigitsPtr` its decimal digits; both are 0 when unknown or
  not applicable. They correspond to ODBC 2.x "precision"/"scale" and are not
  necessarily `SQL_DESC_PRECISION`/`SQL_DESC_SCALE`.
- `NullablePtr` is `SQL_NO_NULLS` (0), `SQL_NULLABLE` (1), or
  `SQL_NULLABLE_UNKNOWN` (2), read from `SQL_DESC_NULLABLE`.
- The function is valid only after `SQLPrepare`, `SQLExecute`, `SQLExecDirect`,
  or a catalog function. Called before execution it is `SQL_ERROR`/`HY010`
  (function sequence error). A prepared statement that is not a
  cursor-specification (returns no result set) is `07005`. A negative
  `BufferLength` is `HY090` (DM).
- An executed statement whose result set was closed/returned to the initial
  state is a function-sequence error again, for both `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)`.
- `SQLDisconnect` frees the statements and explicitly allocated descriptors of
  the connection; a statement call after it is `SQL_INVALID_HANDLE` (D1).
- The reference does not define null `NameLengthPtr`, `DataTypePtr`,
  `ColumnSizePtr`, `DecimalDigitsPtr`, or `NullablePtr`; that is application
  undefined behavior (see "Conflicts / pending").

### Reference digest (verbatim)

From the SQLDescribeCol page above. Do not paraphrase.

**Returns**

SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_STILL_EXECUTING, SQL_ERROR, or
SQL_INVALID_HANDLE.

**Diagnostics (SQLSTATE table)**

When **SQLDescribeCol** returns either SQL_ERROR or SQL_SUCCESS_WITH_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL_HANDLE_STMT and a *Handle* of *StatementHandle*. The
following table lists the SQLSTATE values commonly returned by
**SQLDescribeCol** and explains each one in the context of this function; the
notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver
Manager. The return code associated with each SQLSTATE value is SQL_ERROR,
unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 01004 | String data, right truncated | The buffer \**ColumnName* was not large enough to return the entire column name, so the column name was truncated. The length of the untruncated column name is returned in \**NameLengthPtr*. (Function returns SQL_SUCCESS_WITH_INFO.) |
| 07005 | Prepared statement not a *cursor-specification* | The statement associated with the *StatementHandle* did not return a result set. There were no columns to describe. |
| 07009 | Invalid descriptor index | (DM) The value specified for the argument *ColumnNumber* was equal to 0, and the SQL_ATTR_USE_BOOKMARKS statement option was SQL_UB_OFF. The value specified for the argument *ColumnNumber* was greater than the number of columns in the result set. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation failure | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*. Then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when **SQLDescribeCol** was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL_PARAM_DATA_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) The function was called prior to calling **SQLPrepare**, **SQLExecute**, or a catalog function on the statement handle. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL_NEED_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see SQLEndTran Function. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL_ATTR_CONNECTION_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL_STILL_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

**SQLDescribeCol** can return any SQLSTATE that can be returned by
**SQLPrepare** or **SQLExecute** when called after **SQLPrepare** and before
**SQLExecute**, depending on when the data source evaluates the SQL statement
associated with the statement handle.

**Applicable argument rule (`NullablePtr`, verbatim)**

*NullablePtr* [Output] Pointer to a buffer in which to return a value that
indicates whether the column allows NULL values. This value is read from the
SQL_DESC_NULLABLE field of the IRD. The value is one of the following:

SQL_NO_NULLS: The column does not allow NULL values.

SQL_NULLABLE: The column allows NULL values.

SQL_NULLABLE_UNKNOWN: The driver cannot determine if the column allows NULL
values.

**Comments (verbatim)**

ODBC supports SQL_NULLABLE_UNKNOWN as an extension, even though the Open Group
and SQL Access Group Call Level Interface specification does not specify the
option for **SQLDescribeCol**.

The same three values are what the IRD's `SQL_DESC_NULLABLE` field carries;
`SQLColAttribute`, `SQLGetDescField`, and `SQLGetDescRec` report that field
directly.

## Scenarios

All scenarios are Phase 1 and are matched only on their `role: "assert"` steps.
Setup steps (`alloc_env`, `set_env_attr`, `alloc_dbc`, `connect`, `alloc_stmt`)
are skipped by the matcher; the SQL Server `connect` warning records are not
asserted. The eleven new scenarios (nine flex/portable plus two DM-screened)
are appended after `num_result_cols_invalid_handle` in the `Metadata` domain.

Existing (Phase 1), now asserting the recorded descriptor instead of only the
return:

- `describe_col_identity` (flex / portable) — `customer_id`: name, `SQL_INTEGER`
  (4), size 10, digits 0, `SQL_NO_NULLS` (0).
- `describe_col_name` (flex / portable) — `name`: `SQL_WVARCHAR` (-9), size 64,
  digits 0, no nulls.
- `describe_col_type` (flex / portable) — `revenue`: `SQL_DECIMAL` (3), size 10,
  digits 2, no nulls.
- `describe_col_size` (flex / portable) — `country`: `SQL_VARCHAR` (12), size 2,
  digits 0, no nulls.
- `describe_col_nullable` (flex / portable) — `nullable_value`: `SQL_INTEGER`
  (4), size 10, digits 0, `SQL_NULLABLE` (1).
- `describe_col_timestamp` (flex / portable) — `created_at`:
  `SQL_TYPE_TIMESTAMP` (93), size 23, digits 3, no nulls.
- `describe_col_bit` (flex / portable) — `active`: `SQL_BIT` (-7), size 1,
  digits 0, no nulls.
- `describe_col_double` (flex / portable) — `rating`: `SQL_FLOAT` (6), size 53,
  digits 0, no nulls.

Added by this fixture commit:

- `describe_col_bookmark_zero` (flex / portable) — `ColumnNumber` 0 with
  bookmarks off; proves `SQL_ERROR`/`07009`.
- `describe_col_column_out_of_range` (flex / portable) — `ColumnNumber` 3 on a
  two-column select; proves `SQL_ERROR`/`07009`.
- `describe_col_before_execute` (flex / portable) — describe a never-executed
  statement; proves `SQL_ERROR`/`HY010`.
- `describe_col_after_close_cursor` (flex / portable) — execute, close the
  cursor, then describe; proves `SQL_ERROR`/`HY010`.
- `describe_col_after_free_stmt_close` (flex / portable) — the same sequence
  with `SQLFreeStmt(SQL_CLOSE)`.
- `describe_col_after_non_query` (flex / portable) — execute `set nocount on`
  (no result set), then describe column 1; proves `SQL_ERROR`/`07005`.
- `describe_col_after_disconnect` (flex / portable) — execute, disconnect, then
  describe; D1 invalidation makes the call `SQL_INVALID_HANDLE`.
- `describe_col_name_truncated` (flex / portable) — describe `name` (four
  characters) into a three-character `ColumnName` buffer; proves
  `SQL_SUCCESS_WITH_INFO`/`01004`, the truncated name `"na"`, and
  `NameLengthPtr` 4.
- `describe_col_null_name_buffer` (flex / portable) — pass a null `ColumnName`
  with a valid `NameLengthPtr`; the reference-defined behavior returns
  `SQL_SUCCESS`, no name, and `NameLengthPtr` 4.
- `describe_col_null_handle` (flex / dm) — `SQLDescribeCol(NULL, ...)`; the
  Driver Manager returns `SQL_INVALID_HANDLE`. Reference-only, never replayed.
- `describe_col_after_free_stmt_drop` (flex / dm) — execute, `SQLFreeStmt(
  SQL_DROP)`, then describe the stale handle; the Driver Manager returns
  `SQL_INVALID_HANDLE` (use after free). Reference-only, never replayed.

A prepared-but-not-executed case (`SQLPrepare` then `SQLDescribeCol`) is
reference-defined but not captured: flex does not implement `SQLPrepare` yet,
so the scenario would add a second pending dependency. It belongs to the
`SQLPrepare`/`SQLExecute` PR and is recorded in "Conflicts / pending".

A negative-`BufferLength` (`HY090`) case and null `NameLengthPtr`/other output
pointers were not part of the original fixture. They are now captured
reference-only:

- `describe_col_negative_buffer_length` (flex / dm) — describe `name` with
  `BufferLength` -1; the Driver Manager returns `SQL_ERROR`/`HY090` before the
  driver sees the call. Reference-only, never replayed.
- `describe_col_null_outputs` (flex / dm) — pass each output pointer
  (`NameLengthPtr`, `DataTypePtr`, `ColumnSizePtr`, `DecimalDigitsPtr`,
  `NullablePtr`) as null in turn; the Driver Manager returns `SQL_SUCCESS` for
  all five. The reference defines no behavior for these pointers.
  Reference-only, never replayed.

## Expected outcomes

From `test-data/expected/function-baselines.json`. `—` means no SQLSTATE and no
`result`. `NameLength` is captured only for the steps that pass an explicit
name-buffer length or a null name buffer.

| Scenario | Step id | Call | Return | SQLSTATE | Captured descriptor / result | Match |
|---|---|---|---|---|---|---|
| `describe_col_identity` | `describe_col` | `SQLDescribeCol(stmt, 1)` | `SQL_SUCCESS` | — | `customer_id`, `SQL_INTEGER` (4), size 10, digits 0, nullable 0 | return, result |
| `describe_col_name` | `describe_col` | `SQLDescribeCol(stmt, 2)` | `SQL_SUCCESS` | — | `name`, `SQL_WVARCHAR` (-9), size 64, digits 0, nullable 0 | return, result |
| `describe_col_type` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `select revenue ...` | `SQL_SUCCESS` | — | `revenue`, `SQL_DECIMAL` (3), size 10, digits 2, nullable 0 | return, result |
| `describe_col_size` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `select country ...` | `SQL_SUCCESS` | — | `country`, `SQL_VARCHAR` (12), size 2, digits 0, nullable 0 | return, result |
| `describe_col_nullable` | `describe_col` | `SQLDescribeCol(stmt, 1)` on `cast(null as int)` | `SQL_SUCCESS` | — | `nullable_value`, `SQL_INTEGER` (4), size 10, digits 0, nullable 1 | return, result |
| `describe_col_timestamp` | `describe_col` | `SQLDescribeCol(stmt, 1)` | `SQL_SUCCESS` | — | `created_at`, `SQL_TYPE_TIMESTAMP` (93), size 23, digits 3, nullable 0 | return, result |
| `describe_col_bit` | `describe_col` | `SQLDescribeCol(stmt, 2)` | `SQL_SUCCESS` | — | `active`, `SQL_BIT` (-7), size 1, digits 0, nullable 0 | return, result |
| `describe_col_double` | `describe_col` | `SQLDescribeCol(stmt, 3)` | `SQL_SUCCESS` | — | `rating`, `SQL_FLOAT` (6), size 53, digits 0, nullable 0 | return, result |
| `describe_col_bookmark_zero` | `describe_col` | `SQLDescribeCol(stmt, 0)` | `SQL_ERROR` | `07009` | — | return, sql_state |
| `describe_col_column_out_of_range` | `describe_col` | `SQLDescribeCol(stmt, 3)` on a two-column select | `SQL_ERROR` | `07009` | — | return, sql_state |
| `describe_col_before_execute` | `describe_col` | `SQLDescribeCol(stmt, 1)` before any execute | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `describe_col_after_close_cursor` | `exec_direct` | `SQLExecDirect(stmt, "select customer_id ...")` | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_close_cursor` | `close_cursor` | `SQLCloseCursor(stmt)` | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_close_cursor` | `describe_col` | `SQLDescribeCol(stmt, 1)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `describe_col_after_free_stmt_close` | `exec_direct` | same select | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_free_stmt_close` | `free_stmt_SQL_CLOSE` | `SQLFreeStmt(stmt, SQL_CLOSE)` | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_free_stmt_close` | `describe_col` | `SQLDescribeCol(stmt, 1)` after close | `SQL_ERROR` | `HY010` | — | return, sql_state |
| `describe_col_after_non_query` | `exec_direct` | `SQLExecDirect(stmt, "set nocount on")` | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_non_query` | `describe_col` | `SQLDescribeCol(stmt, 1)` | `SQL_ERROR` | `07005` | — | return, sql_state |
| `describe_col_after_disconnect` | `describe_col` | `SQLDescribeCol(stmt, 1)` after `SQLDisconnect` | `SQL_INVALID_HANDLE` | — (null) | — | return, sql_state |
| `describe_col_name_truncated` | `describe_col` | `SQLDescribeCol(stmt, 2, BufferLength 3)` | `SQL_SUCCESS_WITH_INFO` | `01004` | name `"na"`, `SQL_WVARCHAR` (-9), size 64, digits 0, nullable 0, nameLength 4 | return, result, sql_state |
| `describe_col_null_name_buffer` | `describe_col` | `SQLDescribeCol(stmt, 2, ColumnName NULL)` | `SQL_SUCCESS` | — | name `null`, `SQL_WVARCHAR` (-9), size 64, digits 0, nullable 0, nameLength 4 | return, result |
| `describe_col_null_handle` | `describe_col` | `SQLDescribeCol(NULL, 1)` | `SQL_INVALID_HANDLE` | — | — | return |
| `describe_col_after_free_stmt_drop` | `free_stmt_SQL_DROP` | `SQLFreeStmt(stmt, SQL_DROP)` | `SQL_SUCCESS` | — | — | return |
| `describe_col_after_free_stmt_drop` | `describe_col` | `SQLDescribeCol(stale stmt, 1)` | `SQL_INVALID_HANDLE` | — | — | return |
| `describe_col_negative_buffer_length` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `describe_col_negative_buffer_length` | `describe_col` | `SQLDescribeCol(stmt, 2, BufferLength -1)` | `SQL_ERROR` | `HY090` | — | return, sql_state |
| `describe_col_null_outputs` | `exec_direct` | the two-column select | `SQL_SUCCESS` | — | — | return |
| `describe_col_null_outputs` | `describe_col` | each output pointer null in turn (5 calls) | `SQL_SUCCESS` | — | — | return |

Captured (unmatched) detail:

- `07009` for column 0 carries
  `[Microsoft][ODBC Driver Manager] Invalid descriptor index`; `07009` for an
  out-of-range column carries `[Microsoft][ODBC SQL Server Driver]Invalid
  Descriptor Index`. The message text is advisory; the matched field is the
  SQLSTATE.
- The `HY010` steps carry
  `[Microsoft][ODBC Driver Manager] Function sequence error`. The non-query
  `07005` carries `[Microsoft][ODBC SQL Server Driver]Prepared statement is not
  a cursor-specification`.
- The failed/truncation diagnostics use `diagnostic: "first"` in step args, so
  the replay runner selects the same record. `describe_col_name_truncated`
  matches `sql_state` in addition to `return`/`result`, so replay verifies the
  `01004` truncation warning as well as the truncated name and length; the
  runner arm must surface the first diagnostic's SQLSTATE for a
  `SQL_SUCCESS_WITH_INFO` return.
- `SQL_INVALID_HANDLE` steps record no diagnostics and no SQLSTATE.
  `describe_col_after_disconnect` matches `sql_state` and the capture records
  none, so the host must also leave no diagnostic state for the invalid handle.
- `describe_col_negative_buffer_length` records `SQL_ERROR`/`HY090` with
  `[Microsoft][ODBC Driver Manager] Invalid string or buffer length` (native
  0); the five `describe_col_null_outputs` steps each record `SQL_SUCCESS` with
  no diagnostic.
- The SQLDescribeCol correction changed only the eight pre-existing `match`
  arrays (`["return"]` -> `["return", "result"]`); every other pre-existing
  scenario object is byte-identical. The same commit also fixes the pre-existing
  `disconnect_with_live_desc` capture; that change is recorded in
  `descriptor-handles.md`. The helper records `nameLength` only for the
  explicit-buffer and null-name calls, so the eight result objects keep their
  original shape.

## Host behavior implied

`SQLDescribeCol` reads host-local statement state; it sends no request to the
sidecar and holds no object lock across I/O.

- **Source of truth:** the statement's IRD is materialized from `Result.columns`
  when a prepare, execute, or catalog function installs a result set (ADR 0003
  section 3). A record owns the wire
  `Column { name, type_code, column_size, decimal_digits, nullable, nullability }`,
  plus the additive optional `ColumnDetail detail` (ADR 0033, Phase 10 Slice 1)
  carrying the `SQLColAttribute`/`SQLGetDescField` detail fields. `SQLDescribeCol`
  reads only the five core outputs (`name`, `type_code`, `column_size`,
  `decimal_digits`, and the IRD `SQL_DESC_NULLABLE`) and is unaffected by
  `detail`: a result with `detail` present or absent describes identically.
  When a detail field is absent, the host keeps the derived/empty fallback
  values of `docs/test-specs/phase-10/column-detail-metadata.md` Part 3; a
  present malformed numeric detail value is `SQL_ERROR`/`HY000` at result
  installation, before the statement becomes describeable.
  The IRD's `SQL_DESC_NULLABLE` is the ODBC tri-state `SQL_NO_NULLS` (0),
  `SQL_NULLABLE` (1), or `SQL_NULLABLE_UNKNOWN` (2), materialized once when the
  result is installed: a present `nullability` is used verbatim and must be 0,
  1, or 2, while an absent `nullability` derives 1 from `nullable == true`, else
  0, so every existing sidecar and captured column keeps its exact meaning. The
  function maps, in order, `name` -> `ColumnName`/`NameLengthPtr`,
  `type_code` -> `DataTypePtr`, `column_size` -> `ColumnSizePtr`,
  `decimal_digits` -> `DecimalDigitsPtr`, and the IRD `SQL_DESC_NULLABLE` ->
  `NullablePtr`. `SQLDescribeCol`'s `NullablePtr`, `SQLColAttribute`'s
  `SQL_DESC_NULLABLE`, `SQLGetDescField`'s `SQL_DESC_NULLABLE`, and
  `SQLGetDescRec`'s `NullablePtr` all report the IRD value verbatim; none
  derives it independently.
- **State gates:**
  - A stale token or a disconnected connection is `SQL_INVALID_HANDLE` (D1),
    checked before any metadata read.
  - A statement with no successful execute (`Statement::num_result_cols()` is
    `None`) is `SQL_ERROR`/`HY010`. The existing `executed` flag distinguishes
    this from a successful non-query.
  - A successful non-query execute (`executed` set, IRD records empty) is
    `SQL_ERROR`/`07005`. Check the empty result before the descriptor index so
    `set nocount on` + column 1 is `07005`, not `07009`.
  - `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)` reset the executed state and
    clear the IRD (`statement.rs`), so the follow-up call is `HY010`.
  - `ColumnNumber == 0` is `07009` (bookmarks off). `ColumnNumber >` the IRD
    record count is `07009`.
- **Name conversion and truncation:** the ANSI entrypoint writes the column name
  in the active code page (`platform::encode_ansi`), at most `BufferLength`
  bytes including the NUL. `NameLengthPtr` is the untruncated byte length. When
  the name does not fit, copy `BufferLength` - 1 bytes plus NUL, set
  `NameLengthPtr` to the full length, and return
  `SQL_SUCCESS_WITH_INFO`/`01004`; otherwise copy the whole name plus NUL and
  return `SQL_SUCCESS`. A null `ColumnName` writes nothing and still sets
  `NameLengthPtr`.
- **Argument validation:** a null statement handle is `SQL_INVALID_HANDLE`; a
  negative `BufferLength` is `SQL_ERROR`/`HY090` (reference (DM); captured as
  `describe_col_negative_buffer_length`). A null output pointer is
  application-undefined by the reference; the capture records `SQL_SUCCESS` for
  each of the five (`describe_col_null_outputs`). The host guards every output
  pointer and never dereferences it. The direct-FFI contract is pinned by
  `test-harness/tests/statement_describe_col.rs` (all output pointers null ->
  `SQL_SUCCESS`; `BufferLength` -1 -> `HY090`) and
  `sdk/abi-tests/tests/statement.rs` (the wide form's null name-length pointer,
  then its null metadata-pointer group).
- **ANSI and wide:** only the ANSI `SQLDescribeCol` is captured and required
  now. `SQLDescribeColW` belongs to the wide-entrypoint phase (Phase 5); its
  `BufferLength` and `NameLengthPtr` count `SQLWCHAR` units. The ColumnName
  encoding follows the entrypoint width, not a C target type.

## SQL_NULLABLE_UNKNOWN carriage (this fixture)

This fixture freezes the additive wire and host carriage of
`SQL_NULLABLE_UNKNOWN` (2). The trigger is the Java sample's arbitrary-SQL
fallback: `H2Backend.deriveSchema` collapses JDBC
`ResultSetMetaData.columnNullableUnknown` to "nullable" because
`ColumnSpec.nullable` is a `boolean`, so the IRD cannot represent 2. The
2026-12-02 deferred entry ("SQL_NULLABLE_UNKNOWN is not representable on the
wire") conditioned any change on an unknown-nullability source appearing; this
is that source.

- **Wire shape (additive).** `Column` (`proto/result.proto`) gains
  `optional int32 nullability = 6`, carrying the raw ODBC nullability:
  `SQL_NO_NULLS` (0), `SQL_NULLABLE` (1), or `SQL_NULLABLE_UNKNOWN` (2). The
  change is additive with no `PROTOCOL_VERSION` bump, following
  `free_cursor = 40`/`more_results = 41` and `Value.date = 8`/`Value.time = 9`.
  The legacy `bool nullable = 5` keeps its meaning and stays: an absent
  `nullability` derives 1 from `nullable == true`, else 0, so every existing
  sidecar and every captured column keeps its exact current meaning.
- **Why not an enum or a field-5 type change.**
  `ParameterMetadata.nullable = 4` (`proto/statement.proto`) already carries
  this exact tri-state as an `int32` with the same host validation; proto3
  enums share package scope, and changing field 5's type would break every
  existing sidecar and every captured column.
- **Malformed value.** A present value outside {0, 1, 2} is a malformed reply:
  `SQL_ERROR`/`HY000`, and no result/IRD is installed. This mirrors the
  `ParameterMetadata.nullable` validation in
  `sdk/src/odbc/ffi/statement.rs`.
- **Sidecar consistency.** A sidecar that sets `nullability` keeps `nullable`
  consistent — `true` iff the value is 1, `false` for 0 and for 2 (legacy best
  effort) — so an older host never reports a nullable column as not nullable.
  The host prefers field 6 when present and does not reject an inconsistent
  pair.
- **IRD value.** The IRD record's `SQL_DESC_NULLABLE` becomes the tri-state
  0/1/2 (a `SQLSMALLINT`/`SQLLEN` value, not a bool), materialized once when a
  result is installed from the wire `Column`.
- **Readers.** `SQLDescribeCol`'s `NullablePtr`, `SQLColAttribute`'s
  `SQL_DESC_NULLABLE`, `SQLGetDescField`'s `SQL_DESC_NULLABLE`, and
  `SQLGetDescRec`'s `NullablePtr` all report the IRD value verbatim. They do
  not derive it independently.
- **Sidecar mapping (implementation slice).** JDBC `isNullable`
  `columnNoNulls` (0) -> 0, `columnNullable` (1) -> 1,
  `columnNullableUnknown` (2) -> 2, any other value -> 2 (unknown). Only the
  Java arbitrary-SQL fallback can produce unknown; the catalog paths, the
  CSV-backed samples, and the mock keep known 0/1 values.
- **Implementation-slice test plan.** No capture and no baseline change: no
  capture observes 2 (every captured column is 0/1), and the reference defines
  the value as an ODBC extension. The implementation slice (a later lane-1
  task) proves the contract with a host unit test (each reader reports 2; a
  malformed value is `HY000`), a mock-sidecar wire test (a column with
  `nullability = 2`, plus the absent-field fallback), and a Java JUnit test
  (`deriveSchema`/`ResultProjection` map 0/1/2 and set both wire fields).

`SQL_NO_NULLS`/`SQL_NULLABLE`, every captured column, the expected-outcomes
table, and the replay golden pin are unchanged by this fixture. The
implementation slice reconciles the `SQL_DESC_NULLABLE` field mapping in
`docs/test-specs/phase-1/sql-col-attribute.md` and
`docs/test-specs/phase-5/sql-get-desc-field.md`, and the "never emitted" /
"unrepresentable" statements in `docs/test-specs/phase-0/sql-prepare.md` and
`docs/test-specs/phase-5/sql-describe-col-w.md`; those files are not edited
here.

## Replay plan

- `DriverApi` methods needed: a
  `describe_col(stmt: SQLHSTMT, column: SQLUSMALLINT, buffer_length: SQLSMALLINT)`
  method on the `DriverApi` trait (named after the entrypoint without the `SQL`
  prefix) returning the return code plus name, name length, data type, column
  size, decimal digits, and nullability, and a `SQLDescribeCol` arm in
  `test-harness/src/function_baseline_replay.rs::execute_step`. The arm reads the
  `handle` argument through `ReplayState::handle` (`"stmt"`), passes the
  `bufferLength` argument when present (else 256), and, on success, produces the
  exact `result` object captured here: `name`, `dataType` (symbol),
  `dataTypeCode`, `columnSize`, `decimalDigits`, `nullable`, and `nameLength`
  only for steps whose args carry `bufferLength`/`columnName`. A null
  `ColumnName` step (`columnName: "null"`) passes a null pointer. The
  `describe_col_name_truncated` step matches `sql_state`, so the arm must also
  surface the first diagnostic's SQLSTATE (`01004`) for a
  `SQL_SUCCESS_WITH_INFO` return, like the `SQLGetData` arm.
- Replay test location and scenario filter: the golden replay in
  `test-harness/tests/function_baseline_replay.rs`
  (`function_baselines_replay_against_the_mock`) drives
  `function_baseline_replay::replay_document` against the mock sidecar; the
  harness CLI runs the same set with `--replay`.
- `PENDING_REPLAY` entries this spec adds: **none**. Every flex/portable
  scenario is auto-pending because `SQLDescribeCol` is in `KNOWN_CALLS` but not
  in `SUPPORTED_CALLS`; `classify_scenario` reports the "no replay mapping"
  reason. No explicit entry is needed until a mapping exists and behaves
  differently from the capture.
- `SQL_NULLABLE_UNKNOWN` adds no scenario and no `PENDING_REPLAY` entry: the
  golden pin counts above are unchanged, and the implementation-slice
  mock-sidecar wire test (a `nullability = 2` column and the absent-field
  fallback) is outside the replay set.
- Argument-screen follow-up (`describe_col_negative_buffer_length`,
  `describe_col_null_outputs`): both are `flex` / `dm` and excluded by policy
  like `describe_col_null_handle`; they never replay and add no
  `PENDING_REPLAY` entry, so the golden pin is unchanged. The direct-FFI
  contract is pinned by `test-harness/tests/statement_describe_col.rs`
  (`BufferLength` -1 -> `HY090`; all output pointers null -> `SQL_SUCCESS`) and
  `sdk/abi-tests/tests/statement.rs` (the wide form's null name-length pointer,
  then its null metadata-pointer group). `SQLGetData`'s null-target and
  negative-length paths stay
  reference-only in `docs/test-specs/phase-2/sql-get-data.md`
  (`get_data_null_target`, `get_data_null_target_zero_length`, and the
  negative-`BufferLength` path).
- Assertions: `step_matches` over the steps above; setup steps are skipped.
- Fixture-commit totals against the mock over the 116 catalog scenarios:
  **62 passed, 4 explicit pending, 28 auto-pending, 22 excluded by policy**
  (capture-only or `dm`). The golden pin in
  `replayable_scenarios_are_the_expected_set` is unchanged.
- When the coder adds the mapping and the entrypoint matches the capture, the
  seventeen flex/portable `describe_col_*` scenarios should replay green and
  join the golden pin (62 -> 79). Most of the mock metadata already exists:
  `select customer_id, name ...`, `select country ...`,
  `select created_at, active, rating ...`, `select customer_id ...`, and
  `set nocount on` (zero-column result) are golden or demo cases, and
  `select cast(null as int) as nullable_value` is the demo nullable case.
  `describe_col_type` needs a mock addition: `select revenue from orders order
  by order_id` currently falls through to the one-column `customer_id` demo, but
  the capture requires `revenue`/`SQL_DECIMAL` (3)/10/2, with a matching DECIMAL
  page. That mock change belongs to the implementation commit, like the
  `SQLNumResultCols` non-query and two-column additions. If any scenario
  deviates, do not delete a matched field: add it to `PENDING_REPLAY` with the
  deviation reason and record it in `docs/archive/deferred.md`.

Per-scenario outcome:

| Scenario | Classification | Outcome |
|---|---|---|
| `describe_col_identity` | flex / portable | auto-pending on `SQLDescribeCol`; green once mapped if the IRD record is `customer_id`/4/10/0/0. |
| `describe_col_name` | flex / portable | auto-pending; green once mapped if it is `name`/-9/64/0/0. |
| `describe_col_type` | flex / portable | auto-pending; green once mapped if it is `revenue`/3/10/2/0, after the mock learns `select revenue from orders order by order_id`. |
| `describe_col_size` | flex / portable | auto-pending; green once mapped if it is `country`/12/2/0/0. |
| `describe_col_nullable` | flex / portable | auto-pending; green once mapped if it is `nullable_value`/4/10/0/1. |
| `describe_col_timestamp` | flex / portable | auto-pending; green once mapped if it is `created_at`/93/23/3/0. |
| `describe_col_bit` | flex / portable | auto-pending; green once mapped if it is `active`/-7/1/0/0. |
| `describe_col_double` | flex / portable | auto-pending; green once mapped if it is `rating`/6/53/0/0. |
| `describe_col_bookmark_zero` | flex / portable | auto-pending; green once mapped if column 0 is `07009`. |
| `describe_col_column_out_of_range` | flex / portable | auto-pending; green once mapped if column 3 is `07009`. |
| `describe_col_before_execute` | flex / portable | auto-pending; green once mapped if a never-executed statement is `HY010`. |
| `describe_col_after_close_cursor` | flex / portable | auto-pending; green once mapped if the post-close call is `HY010`. |
| `describe_col_after_free_stmt_close` | flex / portable | auto-pending; green once mapped if the post-close call is `HY010`. |
| `describe_col_after_non_query` | flex / portable | auto-pending; green once mapped if a zero-column executed statement is `07005`. |
| `describe_col_after_disconnect` | flex / portable | auto-pending; green once mapped if D1 invalidation is `SQL_INVALID_HANDLE` with no diagnostic. |
| `describe_col_name_truncated` | flex / portable | auto-pending; green once mapped if it returns `SQL_SUCCESS_WITH_INFO`/`01004`, `"na"`, and nameLength 4 (SQLSTATE matched). |
| `describe_col_null_name_buffer` | flex / portable | auto-pending; green once mapped if a null name returns success, null name, and nameLength 4. |
| `describe_col_null_handle` | flex / dm | never replayed: the Driver Manager screens the null handle; reference-only. |
| `describe_col_after_free_stmt_drop` | flex / dm | never replayed: the Driver Manager screens the stale handle; reference-only. |
| `describe_col_negative_buffer_length` | flex / dm | never replayed: the Driver Manager screens the negative `BufferLength` as `HY090`; reference-only. |
| `describe_col_null_outputs` | flex / dm | never replayed: the reference leaves the output pointers undefined and the capture records `SQL_SUCCESS` for each; reference-only. |

## Conflicts / pending

- **No reference-vs-capture conflict.** The captured `07009` paths match the
  reference's invalid-descriptor-index rule; `HY010` matches "prior to
  prepare/execute/catalog"; `07005` matches "not a cursor-specification";
  truncation matches `01004`; a null `ColumnName` matches "NameLengthPtr will
  still return the total length"; and disconnect invalidation matches the
  reference's descriptor/statement teardown.
- **Bookmark 0 is Driver-Manager-screened but portable.** The `07009` message is
  the Driver Manager's, and it screens column 0 before the SQL Server driver.
  It is still classified flex/portable, following the `SQLNumResultCols`
  sequence-error precedent: direct-FFI callers (the ABI tests and the harness)
  bypass the Driver Manager, so the host must implement the index check itself.
  The out-of-range `07009` is the driver's own.
- **Sequence errors are Driver-Manager-message-screened but portable.** As with
  `SQLNumResultCols`, `HY010` is produced by the Driver Manager for the
  before-execute/after-close calls, but the host must enforce the same state
  rule for direct-FFI callers.
- **Null output pointers and a negative `BufferLength` are captured but
  reference-only.** The reference defines a null `ColumnName` (captured), but
  gives no behavior for a null `NameLengthPtr`, `DataTypePtr`, `ColumnSizePtr`,
  `DecimalDigitsPtr`, or `NullablePtr`. The Windows Driver Manager tolerates
  each: `describe_col_null_outputs` records `SQL_SUCCESS` for all five (probed
  individually first, none faulted). A negative `BufferLength` is the
  reference's (DM) `HY090`; the Driver Manager returns `SQL_ERROR`/`HY090`
  (`describe_col_negative_buffer_length`). Both are `flex` / `dm` and never
  replay. The host's direct-FFI contract is unchanged: a negative
  `BufferLength` is `HY090`, and a null output pointer is guarded, never
  dereferenced. Pinned by `test-harness/tests/statement_describe_col.rs` and
  `sdk/abi-tests/tests/statement.rs`. The `SQLGetData` counterparts
  (`get_data_null_target`, `get_data_null_target_zero_length`, and the
  negative-`BufferLength` path) are reference-only for the same reason.
- **Prepared-but-not-executed is deferred to `SQLPrepare`.** The reference
  allows `SQLDescribeCol` in the prepared state, but flex has no
  `SQLPrepare`/`SQLExecute` yet. Capturing it now would add a second pending
  entrypoint; the scenario belongs to the query-lifecycle PR (ADR 0003
  Sequencing step 4).
- **`SQL_NULLABLE_UNKNOWN` is representable (resolved).** The reference defines
  `SQL_NULLABLE_UNKNOWN` as an ODBC extension for `SQLDescribeCol`, and no
  capture observes 2 (every captured column is 0/1), so no capture can pin it.
  The Java H2 arbitrary-SQL fallback is the unknown-nullability source
  (`ResultSetMetaData.columnNullableUnknown`), and the wire change above is
  additive with no `PROTOCOL_VERSION` bump. The 2026-12-02 entry in
  `docs/archive/deferred.md` is closed by this decision (the architect/main session
  updates it). The implementation slice reconciles the `SQL_DESC_NULLABLE`
  field mapping in `docs/test-specs/phase-1/sql-col-attribute.md` and
  `docs/test-specs/phase-5/sql-get-desc-field.md`, and the "never emitted" /
  "unrepresentable" statements in `docs/test-specs/phase-0/sql-prepare.md` and
  `docs/test-specs/phase-5/sql-describe-col-w.md`.
- **Capture-tool crash in `disconnect_with_live_desc` (resolved).** A full
  `functions` capture temporarily aborted with an access violation inside
  `SQLFreeHandle(SQL_HANDLE_DESC, ...)` when the pre-existing
  `disconnect_with_live_desc` scenario freed a descriptor that `SQLDisconnect`
  already freed. The reference says `SQLDisconnect` frees explicitly allocated
  descriptors, so using the handle afterwards is undefined application behavior;
  the Driver Manager usually returned `SQL_INVALID_HANDLE` but sometimes called
  into the driver and faulted. The scenario now captures only the defined
  behavior (allocate a descriptor, `SQLDisconnect` succeeds with it live), and
  `ScenarioContext.Disconnect` forgets the dropped handle so `Cleanup` does not
  free it. The host's post-disconnect invalidation stays pinned by the direct-FFI
  descriptor conformance test. Two canonical full 116-scenario captures now
  complete without a crash and are byte-identical; see
  `docs/test-specs/phase-1/descriptor-handles.md` and `docs/archive/deferred.md`.
