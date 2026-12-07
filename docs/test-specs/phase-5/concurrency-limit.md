# SQL_MAX_CONCURRENT_ACTIVITIES / SQL_ACTIVE_STATEMENTS (Phase 5)

## Reference

- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (fetched 2026-12-07; source of the digest: the Returns line, the complete
  SQLSTATE table, the argument rules, the open-connection sentence, and the
  `SQL_MAX_CONCURRENT_ACTIVITIES` / `SQL_ACTIVE_STATEMENTS` descriptions)
- Windows SDK `um/sql.h` and `um/sqlext.h` for the InfoType value 1 that both
  names share; the reference page gives no numeric `#define`.
- Roadmap D17: one active statement per connection; statement handles are
  unlimited; "active" follows ODBC (results pending); the sidecar enforces the
  limit and returns its backend's busy SQLSTATE; the host does not duplicate
  the check.

The reference URL is `SQLGetInfo`, not `SQLSetConnectAttr`: the limit is
reported by `SQLGetInfo` and enforced at `SQLExecDirect`. No `SQLSetConnectAttr`
page was needed.

## Reference digest

Verbatim from the page above. Do not paraphrase.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLSTATE

When **SQLGetInfo** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
*HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
following table lists the SQLSTATE values typically returned by **SQLGetInfo**
and explains each one in the context of this function; the notation "(DM)"
precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \*\*InfoValuePtr\* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \*\*StringLengthPtr\*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL\_ODBC\_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory that is required to support execution or completion of the function. |
| HY010 | Function sequence error | (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL\_DRIVER\_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL\_DRIVER\_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and \*\*InfoValuePtr\* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver that corresponds to the *ConnectionHandle* does not support the function. |

### Argument rules

**ConnectionHandle** [Input] Connection handle.

**InfoType** [Input] Type of information.

**InfoValuePtr** [Output] Pointer to a buffer in which to return the
information. Depending on the *InfoType* requested, the information returned
will be one of the following: a null-terminated character string, an
SQLUSMALLINT value, an SQLUINTEGER bitmask, an SQLUINTEGER flag, a SQLUINTEGER
binary value, or a SQLULEN value.

If *InfoValuePtr* is NULL, *StringLengthPtr* will still return the total number
of bytes (excluding the null-termination character for character data)
available to return in the buffer pointed to by *InfoValuePtr*.

**BufferLength** [Input] Length of the \**InfoValuePtr* buffer. If the value in
\*\*InfoValuePtr\* is not a character string or if *InfoValuePtr* is a null
pointer, the *BufferLength* argument is ignored. The driver assumes that the
size of \*\*InfoValuePtr\* is SQLUSMALLINT or SQLUINTEGER, based on the
*InfoType*. If \*\*InfoValuePtr\* is a Unicode string (when calling
**SQLGetInfoW**), the *BufferLength* argument must be an even number; if not,
SQLSTATE HY090 (Invalid string or buffer length) is returned.

**StringLengthPtr** [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the null-termination character for character data)
available to return in \*\*InfoValuePtr\*.

For all other types of data, the value of *BufferLength* is ignored and the
driver assumes the size of \*\*InfoValuePtr\* is SQLUSMALLINT or SQLUINTEGER,
depending on the *InfoType*.

> All calls to **SQLGetInfo** require an open connection, except when the
> *InfoType* is SQL\_ODBC\_VER, which returns the version of the Driver Manager.

### `SQL_MAX_CONCURRENT_ACTIVITIES` and `SQL_ACTIVE_STATEMENTS` (verbatim)

| InfoType | Description |
| --- | --- |
| SQL\_MAX\_CONCURRENT\_ACTIVITIES | 1.0 — An SQLUSMALLINT value that specifies the maximum number of active statements that the driver can support for a connection. A statement is defined as active if it has results pending, with the term "results" meaning rows from a **SELECT** operation or rows affected by an **INSERT**, **UPDATE**, or **DELETE** operation (such as a row count), or if it is in a NEED\_DATA state. This value can reflect a limitation imposed by either the driver or the data source. If there is no specified limit or the limit is unknown, this value is set to zero. This *InfoType* has been renamed for ODBC 3.0 from the ODBC 2.0 *InfoType* SQL\_ACTIVE\_STATEMENTS. |

Information Types Renamed for ODBC 3.x:

| ODBC 2.x InfoType | ODBC 3.x InfoType |
| --- | --- |
| SQL\_ACTIVE\_STATEMENTS | SQL\_MAX\_CONCURRENT\_ACTIVITIES |

## Scenarios

- `concurrency_limit_second_statement_busy` - A second statement cannot execute
  while the first has results pending; the backend's busy SQLSTATE is returned,
  and freeing the first statement releases the connection.

## Expected outcomes

Setup (not matched): `SQLAllocHandle(ENV)`, `SQLSetEnvAttr(ODBC3)`,
`SQLAllocHandle(DBC)`, `SQLDriverConnect`, `SQLAllocHandle(STMT)` `stmt`,
`SQLExecDirect(stmt, SelectCustomerIds)` opening a cursor, and
`SQLAllocHandle(STMT)` `stmt2`. `SelectCustomerIds` is
`select customer_id from customers order by customer_id`.

| Call | Return | SQLSTATE | Match |
|---|---|---|---|
| `SQLExecDirect(stmt2, SelectCustomerIds)` | `SQL_ERROR` | `HY000` | `return`, `sql_state` |
| `SQLFreeHandle(SQL_HANDLE_STMT, stmt)` | `SQL_SUCCESS` | — | `return` |
| `SQLExecDirect(stmt2, SelectCustomerIds)` | `SQL_SUCCESS` | — | `return` |

Captured details for the busy step: `nativeError` 0, message
`[Microsoft][ODBC SQL Server Driver]Connection is busy with results for another hstmt`,
`origin` `driver`. The message is recorded but never asserted. The message
prefix is the SQL Server driver, not the Driver Manager, so the capture is
`portable`, not `dm`.

## Replay plan

- `DriverApi` methods needed: the existing `alloc_handle`, `exec_direct`, and
  `free_handle`; no new `DriverApi` method and no wire change.
- Replay test location and scenario filter:
  `test-harness/tests/function_baseline_replay.rs` replays every
  `replay == "flex" && portability == "portable"` scenario through
  `test-harness/src/function_baseline_replay.rs`.
- Runner change required (coder): the `SQLExecDirect` arm currently asserts
  `expect_arg(step, "handle", "stmt")` and hardcodes `state.stmt`. It must
  resolve the step's handle with `state.handle(arg_str(step, "handle")?)` and
  call `exec_direct(handle, ...)`, matching the `SQLExecute` arm, so the
  `stmt2` steps drive the second statement. The first `SQLExecDirect` still
  records `handle: "stmt"`; the two `stmt2` calls record `handle: "stmt2"`.
- `PENDING_REPLAY` entry this spec adds:
  `concurrency_limit_second_statement_busy` with the reason
  `D17 busy state not enforced by the mock or CSV backends (F3/G10); remove when implemented`.
  The coder implements the busy state in the mock and the three CSV sample
  backends, moves the scenario into the golden replayed set, and removes the
  entry in the same commit. Until then
  `explicit_pending_entries_still_fail_replay` re-validates that it is red (the
  runner rejects the `stmt2` handle before the fix, and the mock accepts the
  second execute after the fix).
- Golden set: `replayable_scenarios_are_the_expected_set` is unchanged; the new
  scenario is pending, not golden.
- Assertions: `step_matches` compares `return` and, for the busy step,
  `sql_state`. Message text and native error are never matched. The successful
  steps match only `return`.

## Conflicts / pending

- **No close-then-execute release case.** `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` are host-local and send nothing to the sidecar
  (D19), so a sidecar cannot observe a cursor close and the capture cannot
  prove the release path through them. The only captured release control is
  `SQLFreeHandle(SQL_HANDLE_STMT)`, which sends `free_stmt`; it succeeds and the
  second statement then executes successfully. No scenario asserts a
  close-then-execute release.
- **No reference/capture conflict.** The reference defines "active" as results
  pending and D17 expects `SQL_ERROR` with the backend's busy SQLSTATE; the
  capture is `SQL_ERROR`/`HY000` from the SQL Server driver, so `flex`/
  `portable` stands.
- **Pending replay.** The scenario is red against the current mock and CSV
  backends because they do not enforce the limit (F3/G10). It is an explicit
  `PENDING_REPLAY` entry; the fixture stays green because the entry is
  re-validated as still failing.
- **`SQL_ACTIVE_STATEMENTS` is the same InfoType 1.** The host already reports
  `1` for both names through `SQLGetInfo`; no new scenario is needed for the
  alias.
