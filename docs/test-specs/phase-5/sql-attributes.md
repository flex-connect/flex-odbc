# Statement and connection attributes (Phase 5)

## Reference

- [SQLSetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17)
- [SQLGetStmtAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetstmtattr-function?view=sql-server-ver17)
- [SQLFreeHandle function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfreehandle-function?view=sql-server-ver17)
- [SQLSetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetconnectattr-function?view=sql-server-ver17)
- [SQLGetConnectAttr function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetconnectattr-function?view=sql-server-ver17)
- Windows SDK `um/sql.h` and `um/sqlext.h` (10.0.26100.0) — the attribute
  identifiers and their values.

The ANSI entrypoints only; the `...W` forms are still Phase 5.

## Reference digest

`SQLSetStmtAttr` / `SQLSetConnectAttr` return `SQL_SUCCESS`,
`SQL_SUCCESS_WITH_INFO`, `SQL_ERROR`, or `SQL_INVALID_HANDLE`. The SQLSTATEs
this slice can produce, as the reference describes them:

| SQLSTATE | Description |
|---|---|
| 01S02 | The driver could not honor the requested value and substituted a similar one; the call returns `SQL_SUCCESS_WITH_INFO`. |
| 24000 | `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` was set and the cursor was open, or `SQL_ATTR_CURRENT_CATALOG` was set while a result set was pending. |
| HY009 | A string attribute was set with a null `ValuePtr`. |
| HY011 | The same four cursor-shaping statement attributes were set and the statement was prepared, or `SQL_ATTR_PACKET_SIZE` was set after the connection was opened. |
| HY017 | `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` was set, or `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` was given an implicitly allocated descriptor other than the statement's original ARD/APD. |
| HY024 | A discrete-set attribute received a value outside its set, or `SQL_ATTR_APP_ROW_DESC`/`SQL_ATTR_APP_PARAM_DESC` received an explicitly allocated descriptor not on the statement's connection. The reference notes the Driver Manager returns `HY024` only for the discrete-set attributes; the driver must verify every other value. |
| HY090 | A string attribute's `StringLength` was negative and not `SQL_NTS`. |
| HY092 | `Attribute` was not valid for the supported ODBC version, or was a read-only attribute. |
| HYC00 | `Attribute` was a valid ODBC attribute the driver does not support. |

`SQLGetStmtAttr` / `SQLGetConnectAttr` additionally return
`SQL_SUCCESS_WITH_INFO`/`01004` when a character value is truncated: the value
is copied to `BufferLength` minus a terminator, NUL-terminated, and the
untruncated byte count is written to `StringLengthPtr`. A null `ValuePtr` writes
no data but still returns the length. For an integer attribute `BufferLength`
and `StringLengthPtr` are not used. An attribute with no default that was never
set, `SQL_ATTR_CURRENT_CATALOG`, returns `SQL_NO_DATA`.
`SQLGetStmtAttr(SQL_ATTR_ROW_NUMBER)` returns `SQL_ERROR`/`24000` when the
cursor is not open, or is positioned before the first row or after the end of
the result set; while a row is positioned it returns `SQL_SUCCESS` with the
1-based row number (see `docs/test-specs/phase-5/sql-get-stmt-attr.md`).

### Explicit application-descriptor assignment (verbatim)

From the SQLSetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**SQLSTATE rows**

> | HY017 | Invalid use of an automatically allocated descriptor handle | (DM) The *Attribute* argument was SQL_ATTR_IMP_ROW_DESC or SQL_ATTR_IMP_PARAM_DESC. (DM) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and the value in *ValuePtr* was an implicitly allocated descriptor handle other than the handle originally allocated for the ARD or APD. |
>
> | HY024 | Invalid attribute value | Given the specified *Attribute* value, an invalid value was specified in *ValuePtr*. (The Driver Manager returns this SQLSTATE only for connection and statement attributes that accept a discrete set of values, such as SQL_ATTR_ACCESS_MODE or SQL_ATTR_ASYNC_ENABLE. For all other connection and statement attributes, the driver must verify the value specified in *ValuePtr*.) The *Attribute* argument was SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC, and *ValuePtr* was an explicitly allocated descriptor handle that is not on the same connection as the *StatementHandle* argument. |

**Descriptor attribute rows**

> | SQL_ATTR_APP_PARAM_DESC (ODBC 3.0) | The handle to the APD for subsequent calls to **SQLExecute** and **SQLExecDirect** on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated APD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated APD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_APP_ROW_DESC (ODBC 3.0) | The handle to the ARD for subsequent fetches on the statement handle. The initial value of this attribute is the descriptor implicitly allocated when the statement was initially allocated. If the value of this attribute is set to SQL_NULL_DESC or the handle originally allocated for the descriptor, an explicitly allocated ARD handle that was previously associated with the statement handle is dissociated from it and the statement handle reverts to the implicitly allocated ARD handle. This attribute cannot be set to a descriptor handle that was implicitly allocated for another statement or to another descriptor handle that was implicitly set on the same statement; implicitly allocated descriptor handles cannot be associated with more than one statement or descriptor handle. |
>
> | SQL_ATTR_IMP_PARAM_DESC (ODBC 3.0) | The handle to the IPD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |
>
> | SQL_ATTR_IMP_ROW_DESC (ODBC 3.0) | The handle to the IRD. The value of this attribute is the descriptor allocated when the statement was initially allocated. The application cannot set this attribute. This attribute can be retrieved by a call to **SQLGetStmtAttr** but not set by a call to **SQLSetStmtAttr**. |

**Comments (dissociation and routing)**

> Calling **SQLSetStmtAttr** for one statement can affect other statements. This occurs when the APD or ARD associated with the statement is explicitly allocated and is also associated with other statements. Because **SQLSetStmtAttr** modifies the APD or ARD, the modifications apply to all statements with which this descriptor is associated. If this is not the required behavior, the application should dissociate this descriptor from the other statements (by calling **SQLSetStmtAttr** to set the SQL_ATTR_APP_ROW_DESC or SQL_ATTR_APP_PARAM_DESC field to a different descriptor handle) before calling **SQLSetStmtAttr** again.
>
> When a descriptor field is set as a result of the corresponding statement attribute being set, the field is set only for the applicable descriptors that are currently associated with the statement identified by the *StatementHandle* argument, and the attribute setting does not affect any descriptors that may be associated with that statement in the future. When a descriptor field that is also a statement attribute is set by a call to **SQLSetDescField**, the corresponding statement attribute is set. If an explicitly allocated descriptor is dissociated from a statement, a statement attribute that corresponds to a header field will revert to the value of the field in the implicitly allocated descriptor.
>
> When a statement is allocated (see **SQLAllocHandle**), four descriptor handles are automatically allocated and associated with the statement. Explicitly allocated descriptor handles can be associated with the statement by calling **SQLAllocHandle** with an *fHandleType* of SQL_HANDLE_DESC to allocate a descriptor handle and then calling **SQLSetStmtAttr** to associate the descriptor handle with the statement.

From the SQLFreeHandle page:

**Returns**

> SQL_SUCCESS, SQL_ERROR, or SQL_INVALID_HANDLE.
>
> If **SQLFreeHandle** returns SQL_ERROR, the handle is still valid.

**SQLSTATE row**

> | HY017 | Invalid use of an automatically allocated descriptor handle. | (DM) The *Handle* argument was set to the handle for an automatically allocated descriptor. |

**Freeing a Descriptor Handle**

> A call to **SQLFreeHandle** with a *HandleType* of SQL_HANDLE_DESC frees the descriptor handle in *Handle*. The call to **SQLFreeHandle** does not release any memory allocated by the application that may be referenced by a pointer field (including SQL_DESC_DATA_PTR, SQL_DESC_INDICATOR_PTR, and SQL_DESC_OCTET_LENGTH_PTR) of any descriptor record of *Handle*. The memory allocated by the driver for fields that are not pointer fields is freed when the handle is freed. When a user-allocated descriptor handle is freed, all statements that the freed handle had been associated with revert to their respective automatically allocated descriptor handles.
>
> Notice that **SQLDisconnect** automatically drops any statements and descriptors open on the connection.

From the SQLGetStmtAttr page:

**Returns**

> SQL_SUCCESS, SQL_SUCCESS_WITH_INFO, SQL_ERROR, or SQL_INVALID_HANDLE.

**Read-only attributes**

> The following statement attributes are read-only, so can be retrieved by **SQLGetStmtAttr**, but not set by **SQLSetStmtAttr**:
>
> - SQL_ATTR_IMP_PARAM_DESC
> - SQL_ATTR_IMP_ROW_DESC
> - SQL_ATTR_ROW_NUMBER

**Argument rules**

> If the value is a SQLULEN value, some drivers may only write the lower 32-bit or 16-bit of a buffer and leave the higher-order bit unchanged. Therefore, applications should use a buffer of SQLULEN and initialize the value to 0 before calling this function. Also, the *BufferLength* and *StringLengthPtr* arguments are not used.

## Scope of this slice

Most values here are host-defined and no SQL Server scenario can assert them;
the contract is the direct-FFI conformance tests. The host records these
attributes locally and sends no sidecar frame. Explicit application-descriptor
assignment additionally has a SQLSRV32 capture (below) for the assignment,
revert, `HY017`, and `SQLFreeHandle` cases; the cross-connection `HY024` case
and the routing rules are reference-derived.

### Statement attributes

| Attribute | Set | Get |
|---|---|---|
| `SQL_ATTR_MAX_ROWS` | stored; 0 is unlimited, a negative value is `HY024` | the stored value |
| `SQL_ATTR_NOSCAN` | `SQL_NOSCAN_OFF`/`ON` stored | the stored value |
| `SQL_ATTR_RETRIEVE_DATA` | `SQL_RD_OFF`/`ON` stored | the stored value |
| `SQL_ATTR_QUERY_TIMEOUT` | 0 only, else `HYC00` | 0 |
| `SQL_ATTR_ROW_ARRAY_SIZE` | any value at least 1 is stored; 0 or negative is `HY024` | the stored value |
| `SQL_ATTR_ROW_BIND_TYPE` | `SQL_BIND_BY_COLUMN` or any non-negative row size is stored; negative is `HY024` | the stored value, written at `SQLUINTEGER` width (a larger stored value reads back its low 32 bits) |
| `SQL_ATTR_ROW_BIND_OFFSET_PTR` | a pointer is stored; a null pointer clears it | the stored pointer |
| `SQL_ATTR_USE_BOOKMARKS` | `SQL_UB_OFF` only; `SQL_UB_ON` is `HYC00` | `SQL_UB_OFF` |
| `SQL_ATTR_ASYNC_ENABLE` | off only, on is `HYC00` | off |
| `SQL_ATTR_CURSOR_TYPE` | `SQL_CURSOR_FORWARD_ONLY` only; a scrollable type is `SQL_SUCCESS_WITH_INFO`/`01S02` and stays forward-only | `SQL_CURSOR_FORWARD_ONLY` |
| `SQL_ATTR_CONCURRENCY` | `SQL_CONCUR_READ_ONLY` only; a non-read-only value is `SQL_SUCCESS_WITH_INFO`/`01S02` and stays read-only | `SQL_CONCUR_READ_ONLY` |
| `SQL_ATTR_CURSOR_SCROLLABLE` | `SQL_NONSCROLLABLE` only, else `HYC00` | `SQL_NONSCROLLABLE` |
| `SQL_ATTR_CURSOR_SENSITIVITY` | `SQL_SENSITIVITY_UNSPECIFIED` only, else `HYC00` | `SQL_SENSITIVITY_UNSPECIFIED` |
| `SQL_ATTR_ENABLE_AUTO_IPD` | 0 only, 1 is `HYC00` | 0 |
| `SQL_ATTR_ROW_NUMBER` | `HY092` (read-only) | the current 1-based row while a row is positioned; `SQL_ERROR`/`24000` when no cursor is open or the cursor is before the first row or past the end |
| `SQL_ATTR_APP_ROW_DESC`, `SQL_ATTR_APP_PARAM_DESC` | an explicitly allocated descriptor on the statement's connection; `SQL_NULL_DESC` or the originally allocated implicit handle dissociates and reverts | the currently associated handle |
| `SQL_ATTR_IMP_ROW_DESC`, `SQL_ATTR_IMP_PARAM_DESC` | `HY017` (read-only) | the implicit handle |
| `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR` | `HYC00` | `HYC00` |
| parameter-array and bookmark-pointer attributes | `HYC00` | `HYC00` |
| anything else | `HY092` | `HY092` |

### Explicit application-descriptor assignment

`ValuePtr` is an `SQLHDESC` for these four attributes; no sidecar frame is
sent. For `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC`:

- An explicitly allocated descriptor on the statement's connection is
  associated with the statement and the call returns `SQL_SUCCESS`.
  `SQLGetStmtAttr` then returns that handle.
- `SQL_NULL_DESC` (a null handle), or the statement's originally allocated
  implicit ARD/APD handle, dissociates a previously associated explicit
  descriptor and reverts the statement to its implicit descriptor. The call
  returns `SQL_SUCCESS`; `SQLGetStmtAttr` returns the implicit handle.
- An implicitly allocated descriptor of another statement, or the statement's
  other implicit descriptor (the APD passed to `SQL_ATTR_APP_ROW_DESC` or the
  ARD passed to `SQL_ATTR_APP_PARAM_DESC`), is `SQL_ERROR`/`HY017`.
- An explicitly allocated descriptor that is not on the statement's connection
  is `SQL_ERROR`/`HY024`.
- `SQL_ATTR_IMP_ROW_DESC` and `SQL_ATTR_IMP_PARAM_DESC` are read-only:
  `SQLSetStmtAttr` on either is `SQL_ERROR`/`HY017`; `SQLGetStmtAttr` returns
  the implicit handle. (This replaces the earlier `HYC00` for the application
  attributes only.)

The association is a pointer swap on the statement, so the rest of the
statement reads and writes route through the associated descriptor:

- `SQLBindCol` and the ARD header attributes (`SQL_ATTR_ROW_BIND_TYPE`,
  `SQL_ATTR_ROW_BIND_OFFSET_PTR`, `SQL_ATTR_ROW_ARRAY_SIZE`) read and write
  the associated ARD; `SQLBindParameter` and the APD header attributes read
  and write the associated APD.
- `SQLFetch` writes the associated ARD's bindings and reads its bind type and
  bind offset; `SQLExecDirect`/`SQLExecute` snapshot the associated APD's
  parameter bindings.
- `SQLFreeStmt(SQL_UNBIND)` clears the associated ARD's bindings and resets its
  `SQL_DESC_COUNT`; `SQLFreeStmt(SQL_RESET_PARAMS)` clears the associated APD
  and resets its `SQL_DESC_COUNT`.
- A change made through one statement is visible to every other statement
  sharing the explicit descriptor (the reference's Caution); a statement
  attribute corresponding to a header field reverts to the implicit
  descriptor's value when the explicit descriptor is dissociated.
- `SQLFreeHandle(SQL_HANDLE_DESC)` on an associated explicit descriptor
  dissociates it from every statement that used it; each statement reverts to
  its implicit ARD/APD. `SQLDisconnect` already invalidates the connection's
  live statements and explicit descriptors.

`SQL_ATTR_MAX_ROWS` is the one stored attribute with behavior: a result set
returns at most that many rows, including the catalog results installed by
`SQLGetTypeInfo`, `SQLTables`, and `SQLColumns`. The cap is applied when the
result is installed and again whenever a later page arrives, so it holds across
`SQLFetch` page boundaries; reaching the cap turns the next fetch into
`SQL_NO_DATA` without asking the sidecar for another page. Setting
`SQL_ATTR_MAX_ROWS` while a cursor is open returns
`SQL_SUCCESS_WITH_INFO`/`01S02`: the open cursor keeps the limit it was
installed with, and the new value applies to later result sets.

Integer output widths: `SQL_ATTR_MAX_ROWS`, `SQL_ATTR_ROW_ARRAY_SIZE`, and
`SQL_ATTR_ROW_NUMBER` are `SQLULEN`; `SQL_ATTR_QUIET_MODE` and
`SQL_ATTR_ROW_BIND_OFFSET_PTR` are `SQLPOINTER`; the rest
(`SQL_ATTR_ROW_BIND_TYPE` included) are `SQLUINTEGER`. The four descriptor
attributes write an `SQLHDESC` (pointer-width) value. The widths are pinned by
unit tests.

`SQL_ATTR_ROW_BIND_TYPE` stores the associated ARD's header field
`SQL_DESC_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR` stores its
`SQL_DESC_BIND_OFFSET_PTR`; both accept a
set while prepared or with a cursor open, send nothing to the sidecar, and are
read back by `SQLGetStmtAttr`. In row-wise mode (`SQL_ATTR_ROW_BIND_TYPE` above
0) `SQLFetch` reads the offset fresh on each call and adds it to every bound
data and indicator address; the stored row size does not itself shift a
single-row fetch. In column-wise mode (`SQL_BIND_BY_COLUMN`) the binding offset
is 0, so the pointer is stored and read back but neither applied nor
dereferenced. The full rules are in
`docs/test-specs/phase-5/sql-row-wise-binding.md` (reference-derived, no
capture).

Setting `SQL_ATTR_CONCURRENCY`, `SQL_ATTR_CURSOR_TYPE`,
`SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` while a cursor is open is
`24000`; on a prepared statement it is `HY011`. Both are checked before the
value, and hold even for a set to the current value.

Statement attributes require an open connection. A stale handle, a null handle,
or a statement whose connection was disconnected is `SQL_INVALID_HANDLE`.

### Connection attributes

| Attribute | Set | Get |
|---|---|---|
| `SQL_ATTR_ACCESS_MODE` | `SQL_MODE_READ_WRITE`/`READ_ONLY`, else `HY024` | the stored value |
| `SQL_ATTR_LOGIN_TIMEOUT`, `SQL_ATTR_CONNECTION_TIMEOUT` | a non-negative value, else `HY024` | the stored value |
| `SQL_ATTR_PACKET_SIZE` | a non-negative value, else `HY024`; after connect `HY011` | the stored value |
| `SQL_ATTR_QUIET_MODE` | stored as a window handle | the stored value |
| `SQL_ATTR_CURRENT_CATALOG` | a string; null `ValuePtr` is `HY009`, a bad length `HY090`, a pending result set `24000` | the stored string, truncation `01004`; `SQL_NO_DATA` before it is set |
| `SQL_ATTR_AUTOCOMMIT` | `SQL_AUTOCOMMIT_ON` only, off is `HYC00` | on |
| `SQL_ATTR_TXN_ISOLATION` | `SQL_TXN_READ_COMMITTED` only, others `HYC00` | `SQL_TXN_READ_COMMITTED` |
| `SQL_ATTR_ASYNC_ENABLE` | off only, on is `HYC00` | off |
| `SQL_ATTR_DISCONNECT_BEHAVIOR` | `SQL_DRIVER_NOPROMPT` only, else `HYC00` | `SQL_DRIVER_NOPROMPT` |
| `SQL_ATTR_AUTO_IPD` | `HY092` (read-only) | 0 |
| `SQL_ATTR_CONNECTION_DEAD` | `HY092` (read-only) | `SQL_CD_FALSE` while open, `SQL_CD_TRUE` after disconnect |
| `SQL_ATTR_METADATA_ID` | `HYC00` | `HYC00` |
| trace, trace file, translation, cursor-library, enlistment attributes | `HYC00` | `HYC00` |
| anything else | `HY092` | `HY092` |

The connection attributes are host-local and are accepted before `SQLConnect`
and after `SQLDisconnect` where their value is not live; the reference's
`08003` applies to attributes whose behavior needs an open connection, and none
of the recorded ones do. `SQL_ATTR_PACKET_SIZE` is the exception the reference
names: it must be set before the connection opens, and a later set is `HY011`.
`SQL_ATTR_CURRENT_CATALOG` is an informational string for the fixture backend,
which exposes no catalog hierarchy; setting it records the string and changing
it has no sidecar effect, but the reference's pending-result-set gate still
applies (`24000`). Reading the catalog before it is set is `SQL_NO_DATA`,
because the attribute has no default.

## Scenarios

- `set_stmt_attr_app_descriptor_assignment` — one explicitly allocated descriptor assigned to both `SQL_ATTR_APP_ROW_DESC` and `SQL_ATTR_APP_PARAM_DESC` is `SQL_SUCCESS` (existing capture, unchanged).
- `set_stmt_attr_app_desc_assignment_round_trip` — the assigned explicit descriptor is returned by `SQLGetStmtAttr` for both attributes, and its `SQL_DESC_ARRAY_SIZE` 4 reads back through the returned handle (the implicit descriptor would be 1).
- `set_stmt_attr_app_desc_revert_to_implicit` — `SQL_NULL_DESC` dissociates the explicit descriptor from both attributes and reverts to the implicit ARD/APD; the implicit default array size 1 reads back.
- `set_stmt_attr_app_row_desc_implicit_apd` — the statement's own implicit APD passed as `SQL_ATTR_APP_ROW_DESC` is `SQL_ERROR`/`HY017`; the reference marks this clause (DM).
- `free_desc_dissociates_app_descriptors` — `SQLFreeHandle(SQL_HANDLE_DESC)` on an associated explicit descriptor dissociates it from the statement and both attributes revert to the implicit descriptors (array size 1).

## Expected outcomes

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetStmtAttr(APP_ROW_DESC)` after assignment | `SQL_SUCCESS` | — | return; handle non-null |
| `SQLGetDescField(returned ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_PARAM_DESC, explicit desc)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(returned APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 4 |
| `SQLSetStmtAttr(APP_ROW_DESC, SQL_NULL_DESC)` | `SQL_SUCCESS` | — | return, sql_state |
| `SQLGetDescField(reverted ARD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |
| `SQLSetStmtAttr(APP_ROW_DESC, implicit APD)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLSetStmtAttr(APP_ROW_DESC, explicit desc from another connection)` | `SQL_ERROR` | `HY024` | return, sql_state (reference-derived; no capture) |
| `SQLSetStmtAttr(IMP_ROW_DESC / IMP_PARAM_DESC, any value)` | `SQL_ERROR` | `HY017` | return, sql_state |
| `SQLFreeHandle(SQL_HANDLE_DESC, associated desc)` | `SQL_SUCCESS` | — | return |
| `SQLGetDescField(reverted ARD/APD, SQL_DESC_ARRAY_SIZE)` | `SQL_SUCCESS` | — | return, result = 1 |

## Replay plan

- `DriverApi` methods needed: the existing `set_stmt_attr_handle`,
  `get_stmt_attr_handle`, `free_handle`, and `get_desc_field_numeric`; the
  runner's `desc` and `null` value kinds cover every captured step.
- Replay test location and scenario filter: `test-harness/src/function_baseline_replay.rs`
  replays every `replay == "flex" && portability == "portable"` scenario.
  `set_stmt_attr_app_row_desc_implicit_apd` is `dm` and never replays.
- `PENDING_REPLAY` entries this spec adds or removes: the tester adds none (the
  task plan reserves the table for the coder). `set_stmt_attr_app_descriptor_assignment`
  stays until the host replays it green; the coder's implementation commit
  removes it and adds the three new golden names to
  `replayable_scenarios_are_the_expected_set`. Until that commit the three new
  flex/portable scenarios fail replay with `set_stmt_attr: return -1 (expected 0 / SQL_SUCCESS)`
  because the host still returns `HYC00`.
- Assertions: `step_matches` over return, SQLSTATE, and the recorded
  `result` values.

## Conflicts / pending

- No capture/reference conflict: SQLSRV32 returns `SQL_SUCCESS` for the
  assignment, `HY017` for the implicit APD, and dissociates on `SQL_NULL_DESC`
  and on descriptor free, matching the reference.
- `HY024` (explicit descriptor on another connection) is reference-derived:
  the capture context and the replay state hold one connection, so a
  two-connection capture could not replay. The host verifies the descriptor's
  connection and returns `HY024`.
- The `HY017` scenario is `dm`: the captured diagnostic is
  `[Microsoft][ODBC Driver Manager] Invalid use of an automatically-allocated
  descriptor handle`. The direct-FFI rule is reference-derived and host-tested.
- The three new flex/portable scenarios are red at fixture time by design;
  the coder's implementation commit replays them green.

## Conformance tests

- `test-harness/tests/statement_attributes.rs` — defaults, read-backs, the
  `SQL_ATTR_MAX_ROWS` cursor cap (within a page, restored to unlimited, and the
  `01S02` set on an open cursor), the live row number and its `24000` states
  (never prepared, prepared, executed but not fetched, past the end,
  closed cursor, and non-query), the `01S02`
  substitutions, the `24000`/`HY011` sequencing gates, and every error path in
  the table.
- `test-harness/tests/connection_attributes.rs` — pre-connect and post-connect
  defaults, round-trips, the pre-connect `SQL_ATTR_PACKET_SIZE` rule, catalog
  text including truncation, `SQL_NO_DATA` before it is set, the `24000`
  pending-result-set gate, and a null output pointer, `SQL_ATTR_CONNECTION_DEAD`
  across disconnect, and the error paths.
- `sdk/abi-tests/tests/statement.rs::attributes_through_the_dll` — the same
  behavior through the real DLL and C ABI, including that the four entrypoints
  are exported.
- `sdk/abi-tests/tests/statement.rs::{set_stmt_attr_row_bind_type_through_the_dll, set_stmt_attr_row_bind_offset_ptr_through_the_dll, fetch_applies_bind_offset_through_the_dll}` — the two attributes and the fetch address arithmetic through the DLL and the C ABI.
- `test-harness/tests/statement_attributes.rs` — the explicit application-descriptor
  assignment: round-trip and revert, `HY017` for the statement's other implicit
  descriptor and for the read-only IMP attributes, `HY024` for a descriptor on
  another connection, routing through the associated ARD/APD (`SQLBindCol`,
  `SQLBindParameter`, the three ARD header attributes, `SQL_UNBIND`,
  `SQL_RESET_PARAMS`, and the execute/fetch reads), shared-descriptor
  visibility across two statements, and `SQLFreeHandle(SQL_HANDLE_DESC)`
  dissociation.
- `sdk/abi-tests/tests/statement.rs` — the assignment, read-back, and revert
  through the real DLL and the C ABI.
- `sdk/src/odbc/attributes.rs` unit tests pin the tables and the output widths.
- `test-harness/tests/connection_get_functions.rs` reports the four functions as
  supported and keeps the whole supported-function surface pinned.

## Deferred

- APD/parameter bind offsets and types and parameter arrays; those attributes
  stay `HYC00`. Row-wise binding and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are
  specified in `docs/test-specs/phase-5/sql-row-wise-binding.md`, and array
  binding, block cursors, `SQL_ATTR_ROWS_FETCHED_PTR`, and
  `SQL_ATTR_ROW_STATUS_PTR` in `docs/test-specs/phase-5/sql-array-binding.md`
  (both reference-derived, no capture). Explicit application-descriptor
  assignment is specified in this file;
  `SQL_ATTR_IMP_ROW_DESC`/`SQL_ATTR_IMP_PARAM_DESC` remain `HY017`.
- The `...W` attribute entrypoints.
- `SQL_ATTR_ASYNC_ENABLE`/`SQL_ATTR_QUERY_TIMEOUT` behavior awaits cancellation
  and timeouts (#1, ADR 0002).
