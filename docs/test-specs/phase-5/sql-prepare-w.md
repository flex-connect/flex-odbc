# SQLPrepareW (Phase 5)

## Reference

- [SQLPrepare function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlprepare-function?view=sql-server-ver17)
- [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17)
- Windows SDK `um/sql.h` (10.0.26100.0) for `SQLWCHAR`, `SQL_NTS`, and `SQLINTEGER`.

This is a **reference-derived spec**. There is no SQL Server capture for the wide
entrypoint and CI has no SQL Server, so no `ScenarioDefinition` is added and
`test-data/expected/function-baselines.json` is unchanged. The precedent is
`docs/test-specs/phase-5/sql-exec-direct-w.md`, `sql-driver-connect-w.md`, and
`sql-connect-w.md`. The test of record is the direct-FFI ABI test; the
capture-based replay set is unchanged.

The target is `SQLPrepareW` only. The ANSI `SQLPrepare` is already landed
(`sdk/src/odbc/ffi/statement.rs`) and is the behavioral template. The wide form
changes only the boundary: `StatementText` is UTF-16LE and `TextLength` is a
`SQLWCHAR` (16-bit unit) count. The decoded Rust `String` goes through the
shared prepare path, so this slice adds no protocol frame and no sidecar-visible
width. Statement text is read by the statement-text reader in
`sdk/src/odbc/ffi/strings.rs`; its `MAX_STATEMENT_BYTES` /
`MAX_STATEMENT_UNITS` caps are defined in `sdk/src/odbc/statement_text.rs` and
derived from the 64 MiB gRPC message bound (see
step 6); other input strings keep `MAX_STRING_BYTES` / `MAX_STRING_UNITS`.

Unlike `SQLExecDirectW`, the mock **echoes the query text for `prepare`**, so
the ABI test can assert the decoded UTF-16 text end to end, including non-ASCII.
See "Report channel" under the test plan.

## Reference digest

Verbatim from the pages above. Do not paraphrase.

### Syntax

```cpp
SQLRETURN SQLPrepare(  
   SQLHSTMT      StatementHandle,  
   SQLCHAR *     StatementText,  
   SQLINTEGER    TextLength);  
```

The wide form `SQLPrepareW` substitutes `SQLWCHAR *` for `StatementText`;
`TextLength` stays `SQLINTEGER`.

### Arguments

*StatementHandle* [Input] Statement handle.

*StatementText* [Input] SQL text string.

*TextLength* [Input] Length of \**StatementText* in characters.

### Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_STILL\_EXECUTING, SQL\_ERROR, or
SQL\_INVALID\_HANDLE.

### SQLSTATE

The function page's table, verbatim. The notation "(DM)" precedes the
descriptions of SQLSTATEs returned by the Driver Manager; the return code
associated with each SQLSTATE value is SQL\_ERROR unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01S02 | Option value changed | A specified statement attribute was invalid because of implementation working conditions, so a similar value was temporarily substituted. (**SQLGetStmtAttr** can be called to determine what the temporarily substituted value is.) The substitute value is valid for the *StatementHandle* until the cursor is closed. The statement attributes that can be changed are: SQL\_ATTR\_CONCURRENCY SQL\_ATTR\_CURSOR\_TYPE SQL\_ATTR\_KEYSET\_SIZE SQL\_ATTR\_MAX\_LENGTH SQL\_ATTR\_MAX\_ROWS SQL\_ATTR\_QUERY\_TIMEOUT SQL\_ATTR\_SIMULATE\_CURSOR (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| 21S01 | Insert value list does not match column list | \**StatementText* contained an **INSERT** statement, and the number of values to be inserted did not match the degree of the derived table. |
| 21S02 | Degree of derived table does not match column list | \**StatementText* contained a **CREATE VIEW** statement, and the number of names specified is not the same degree as the derived table defined by the query specification. |
| 22018 | Invalid character value for cast specification | \**StatementText* contained a SQL statement that contained a literal or parameter, and the value was incompatible with the data type of the associated table column. |
| 22019 | Invalid escape character | The argument *StatementText* contained a **LIKE** predicate with an **ESCAPE** in the **WHERE** clause, and the length of the escape character following **ESCAPE** was not equal to 1. |
| 22025 | Invalid escape sequence | The argument *StatementText* contained "**LIKE***pattern value***ESCAPE***escape character*" in the **WHERE** clause, and the character following the escape character in the pattern value was neither "%" nor "\_". |
| 24000 | Invalid cursor state | (DM) A cursor was open on the *StatementHandle*, and **SQLFetch** or **SQLFetchScroll** had been called. A cursor was open on the *StatementHandle*, but **SQLFetch** or **SQLFetchScroll** had not been called. |
| 34000 | Invalid cursor name | \**StatementText* contained a positioned **DELETE** or a positioned **UPDATE**, and the cursor referenced by the statement being prepared was not open. |
| 3D000 | Invalid catalog name | The catalog name specified in *StatementText* was invalid. |
| 3F000 | Invalid schema name | The schema name specified in *StatementText* was invalid. |
| 42000 | Syntax error or access violation | \**StatementText* contained a SQL statement that was not preparable or contained a syntax error. \**StatementText* contained a statement for which the user did not have the required privileges. |
| 42S01 | Base table or view already exists | \**StatementText* contained a **CREATE TABLE** or **CREATE VIEW** statement, and the table name or view name specified already exists. |
| 42S02 | Base table or view not found | \**StatementText* contained a **DROP TABLE** or a **DROP VIEW** statement, and the specified table name or view name did not exist. \**StatementText* contained an **ALTER TABLE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE VIEW** statement, and a table name or view name defined by the query specification did not exist. \**StatementText* contained a **CREATE INDEX** statement, and the specified table name did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and the specified table name or view name did not exist. \**StatementText* contained a **SELECT** statement, and a specified table name or view name did not exist. \**StatementText* contained a **DELETE**, **INSERT**, or **UPDATE** statement, and the specified table name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a table specified in a constraint (referencing a table other than the one being created) did not exist. |
| 42S11 | Index already exists | \**StatementText* contained a **CREATE INDEX** statement, and the specified index name already existed. |
| 42S12 | Index not found | \**StatementText* contained a **DROP INDEX** statement, and the specified index name did not exist. |
| 42S21 | Column already exists | \**StatementText* contained an **ALTER TABLE** statement, and the column specified in the **ADD** clause is not unique or identifies an existing column in the base table. |
| 42S22 | Column not found | \**StatementText* contained a **CREATE INDEX** statement, and one or more of the column names specified in the column list did not exist. \**StatementText* contained a **GRANT** or **REVOKE** statement, and a specified column name did not exist. \**StatementText* contained a **SELECT**, **DELETE**, **INSERT**, or **UPDATE** statement, and a specified column name did not exist. \**StatementText* contained a **CREATE TABLE** statement, and a column specified in a constraint (referencing a table other than the one being created) did not exist. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the \*MessageText* buffer describes the error and its cause. |
| HY001 | Memory allocation error | The driver was unable to allocate memory required to support execution or completion of the function. |
| HY008 | Operation canceled | Asynchronous processing was enabled for the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle*, and then the function was called again on the *StatementHandle*. The function was called, and before it completed execution, **SQLCancel** or **SQLCancelHandle** was called on the *StatementHandle* from a different thread in a multithread application. |
| HY009 | Invalid use of null pointer | (DM) *StatementText* was a null pointer. |
| HY010 | Function sequence error | (DM) An asynchronously executing function was called for the connection handle that is associated with the *StatementHandle*. This asynchronous function was still executing when the **SQLPrepare** function was called. (DM) **SQLExecute**, **SQLExecDirect**, or **SQLMoreResults** was called for the *StatementHandle* and returned SQL\_PARAM\_DATA\_AVAILABLE. This function was called before data was retrieved for all streamed parameters. (DM) An asynchronously executing function (not this one) was called for the *StatementHandle* and was still executing when this function was called. (DM) **SQLExecute**, **SQLExecDirect**, **SQLBulkOperations**, or **SQLSetPos** was called for the *StatementHandle* and returned SQL\_NEED\_DATA. This function was called before data was sent for all data-at-execution parameters or columns. |
| HY013 | Memory management error | The function call could not be processed because the underlying memory objects could not be accessed, possibly because of low memory conditions. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. |
| HY117 | Connection is suspended due to unknown transaction state. Only disconnect and read-only functions are allowed. | (DM) For more information about suspended state, see [SQLEndTran Function](sqlendtran-function). |
| HYC00 | Optional feature not implemented | The concurrency setting was invalid for the type of cursor defined. The SQL\_ATTR\_USE\_BOOKMARKS statement attribute was set to SQL\_UB\_VARIABLE, and the SQL\_ATTR\_CURSOR\_TYPE statement attribute was set to a cursor type for which the driver does not support bookmarks. |
| HYT00 | Timeout expired | The timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |
| IM001 | Driver does not support this function | (DM) The driver associated with the *StatementHandle* does not support the function. |
| IM017 | Polling is disabled in asynchronous notification mode | Whenever the notification model is used, polling is disabled. |
| IM018 | **SQLCompleteAsync** has not been called to complete the previous asynchronous operation on this handle. | If the previous function call on the handle returns SQL\_STILL\_EXECUTING and if notification mode is enabled, **SQLCompleteAsync** must be called on the handle to do post-processing and complete the operation. |

SQLSTATEs this slice can produce: `HY009`, `HY090`, `24000`, `HY000`,
`08S01`, any sidecar-supplied operation state passed through `handle_operation`
(the mock's `42S02` is used below), and `SQL_INVALID_HANDLE` (a return code, not
an SQLSTATE). The host sets `HY009` for a null text pointer, `HY090` for a zero
or negative length other than `SQL_NTS`, `HY000` for statement text above
`MAX_STATEMENT_UNITS`, and `24000` for an open cursor itself. The landed ANSI
implementation does **not** snapshot bindings or convert parameters at prepare,
so the `SQLExecDirect`/`SQLExecute` parameter-conversion states (`07002`,
`07006`, `07S01`, `22001`, `22003`, `22018`, `HYC00` parameter clauses, bind-time
`HY105`) do not arise from this function.

**States with no applicable row for this slice.** Do not assign them:

- `08001` has **no row on this table**. The shared ANSI path sets it when the
  environment is not available; that is inherited host behavior, not changed or
  newly exercised here (see Resolved decisions). `08003` also has no row, and is
  unreachable because the host checks the connection's connected flag before any
  request.
- `07005` has no row; it belongs to `SQLDescribeCol`, not `SQLPrepare`.
- `HY010` rows cover only async and streamed/data-at-execution state, none of
  which exists here. `SQLPrepare` itself does not produce it. (`SQLRowCount`
  after a successful prepare is `HY010`; that is a different function's state.)
- `HY008`, `HY117`, `IM001`, `IM017`, `IM018` are async/DM-only; async is out of
  scope and the ABI tests bypass the DM.
- `HY001`/`HY013` are allocation paths with no injection in this tier.
- `01000`/`01S02` are `SQL_SUCCESS_WITH_INFO` paths; this host's prepare never
  posts an informational record or substitutes an attribute.
- `HYC00` has a row but describes a cursor/concurrency setting; prepare does not
  examine statement attributes.
- `HYT00`/`HYT01` require a timeout path; none exists.
- `21S01`, `21S02`, `22018`, `22019`, `22025`, `34000`, `3D000`, `3F000`,
  `42000`, `42S01`, `42S02`, `42S11`, `42S12`, `42S21`, `42S22` are server-side
  prepare errors. The host defers SQL validation to the backend, so these reach
  the driver only as a sidecar-supplied operation state through
  `handle_operation` when a backend rejects at prepare. The mock's
  `prepare-fail` mode supplies `42S02` in the test; the host itself never parses
  SQL.

`HY009`, the `TextLength` clause of `HY090`, and `24000` are marked "(DM)" on the
table, but the landed ANSI host enforces all three and the ABI tests bypass the
Driver Manager, so the wide form must match. The ANSI captures corroborate this:
`prepare_null_string` is flex/portable `HY009`, `prepare_negative_length` is
flex `HY090`, and `prepare_after_open_cursor*` and `prepare_after_exec_direct`
are flex `24000`.

### Argument rules

Applicable rules from the function page, verbatim:

- *StatementHandle* [Input] Statement handle.
- *StatementText* [Input] SQL text string.
- *TextLength* [Input] Length of \**StatementText* in characters.

The function page contains no separate "Unicode" heading and no prose about
`SQL_NTS`; do not attribute either to it. `SQL_NTS` is `-3` in `um/sql.h`, and
the `HY090` row above accepts it by excluding it from the invalid-length rule.
The unit definition is on the Unicode Function Arguments page.

### Unicode argument units

Verbatim from [Unicode Function Arguments](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/unicode-function-arguments?view=sql-server-ver17):

> For Unicode functions that always return or take strings or length arguments,
> the arguments are passed as count-of-characters. For functions that return
> length information for server data, the display size and precision are
> described in number of characters. When a length (transfer size of the data)
> could refer to string or nonstring data, the length is described in octet
> lengths. For example, **SQLGetInfoW** will still take the length as
> count-of-bytes, but **SQLExecDirectW** will use count-of-characters.
>
> Count-of-characters refers to the number of bytes (octets) for ANSI functions
> and the number of WCHAR (16-bit words) for UNICODE functions. In particular, a
> double-byte character sequence (DBCS) or a multibyte character sequence (MBCS)
> can be composed of multiple bytes. A UTF-16 Unicode character sequence can be
> composed of multiple WCHARs.

The same page's list of functions that support both Unicode (W) and ANSI (A)
versions includes **SQLPrepare**. The page's explicit count-of-characters example
names `SQLExecDirectW`; `SQLPrepareW` takes a character length and is in the
list, so the same rule applies: `TextLength` is **`SQLWCHAR` (16-bit word)
counts**, not bytes. A non-BMP character encoded as a surrogate pair is two
`SQLWCHAR`s and counts as two. This is the entrypoint convention; it is distinct
from `SQL_C_WCHAR` **target buffers** (`SQLGetData`/`SQLBindCol`), whose
`BufferLength` and indicator stay byte-counted per the earlier architect
decision in `docs/archive/deferred.md`.

### Comments (applicable)

Verbatim from the function page:

> Some drivers cannot return syntax errors or access violations when the
> application calls **SQLPrepare**. A driver can handle syntax errors and access
> violations, only syntax errors, or neither syntax errors nor access
> violations. Therefore, an application must be able to handle these conditions
> when calling subsequent related functions such as **SQLNumResultCols**,
> **SQLDescribeCol**, **SQLColAttribute**, and **SQLExecute**.

> After a statement is prepared, the application uses the statement handle to
> refer to the statement in later function calls. The prepared statement
> associated with the statement handle can be re-executed by calling
> **SQLExecute** until the application frees the statement with a call to
> **SQLFreeStmt** with the SQL\_DROP option or until the statement handle is used
> in a call to **SQLPrepare**, **SQLExecDirect**, or one of the catalog
> functions (**SQLColumns**, **SQLTables**, and so on). Once the application
> prepares a statement, it can request information about the format of the
> result set.

> For maximum interoperability, an application should unbind all parameters that
> applied to an old SQL statement before preparing a new SQL statement on the
> same statement.

This confirms deferred server-side validation: the driver may return
`SQL_SUCCESS` from prepare for SQL the backend will reject at execute, and a new
prepare replaces the prior prepared statement.

## Host behavior contract

The wide entrypoint mirrors `SQLPrepare` exactly, with UTF-16LE `StatementText`
at the boundary. It decodes to a Rust `String` with the statement-text reader
in `strings.rs` (its `MAX_STATEMENT_BYTES`/`MAX_STATEMENT_UNITS` caps are
defined in `sdk/src/odbc/statement_text.rs`; see
step 6) and reuses the landed shared path. The sidecar is not aware of the
width and no protocol field changes. There are no output arguments.

Validation and call order, checked in this order:

1. **Handle.** `guard_with_handle(SQL_HANDLE_STMT, ...)`; a wrong handle type, a
   null handle, a bogus token, or a stale/freed token is `SQL_INVALID_HANDLE`
   with no diagnostic.
2. **Connection state.** Resolve the statement's DBC; a disconnected
   connection is `SQL_INVALID_HANDLE` (the same condition `SQLDisconnect`
   leaves behind after invalidating the live statement, D1). Not `08003`, not
   `HY010`.
3. **Clear diagnostics** on the statement.
4. **Null text.** A null `StatementText` is `SQL_ERROR`/`HY009`. The null check
   precedes the length check, so a null pointer with `TextLength` 0 or `-5` is
   `HY009`, **not** `HY090` and **not** an empty string. (This entrypoint-level
   check comes before the statement-text reader; it overrides that reader's
   null-is-empty rule.)
5. **Length.** `TextLength <= 0 && TextLength != SQL_NTS` is
   `SQL_ERROR`/`HY090`. A non-null empty string must therefore be passed with
   `SQL_NTS` to be valid; explicit length 0 is `HY090`.
6. **Read the text** with the statement-text reader in `strings.rs`
   (`SQLINTEGER` is `i32` on 64-bit Windows; no narrowing, unlike `SQLConnectW`).
   Statement text has its own caps defined in `sdk/src/odbc/statement_text.rs`,
   derived from the 64 MiB gRPC message bound
   (`MAX_MESSAGE_SIZE`) minus envelope headroom: `STATEMENT_HEADROOM` = 64 KiB
   (65,536 bytes) for the envelope, request fields, and query field tag/length
   varint; `MAX_STATEMENT_BYTES` = `MAX_MESSAGE_SIZE - STATEMENT_HEADROOM` =
   67,043,328 bytes; and `MAX_STATEMENT_UNITS` = `MAX_STATEMENT_BYTES / 2` =
   33,521,664 `SQLWCHAR` units. Other input strings keep `MAX_STRING_BYTES`
   (1 MiB) / `MAX_STRING_UNITS` (524,288 units) and `HY090`.
   - `SQL_NTS` (`-3`) scans to the first NUL `SQLWCHAR`, bounded by
     `MAX_STATEMENT_UNITS` (33,521,664 units, a host limit). Reaching the bound
     without a NUL is `StringTooLong` -> `SQL_ERROR`/`HY000` (GeneralError).
   - Any other negative length was already rejected in step 5 (`HY090`).
   - A non-negative length reads exactly that many `SQLWCHAR`s (it does not scan
     for a NUL). `TextLength` is `SQLINTEGER`, so lengths above `i16::MAX` are
     valid; a length above `MAX_STATEMENT_UNITS` is `StringTooLong` ->
     `SQL_ERROR`/`HY000` and the buffer is **not** read. The bound is a host
     limit, not an ODBC rule.
   - Decode as UTF-16LE with the host's existing lossy convention
     (`String::from_utf16_lossy`); lone surrogates are not specified by the
     reference and are not tested.
   - **Empty decoded text is not a host error.** With `SQL_NTS` and an empty
     string the call forwards an empty query; the outcome is the sidecar's.
     The ANSI capture `prepare_empty_string` records `SQL_SUCCESS`.
7. **Open cursor.** An open cursor on the statement is
   `SQL_ERROR`/`24000` before any request, whether or not a row was fetched
   (`stmt.result` is `Some`). This check follows the text validation and
   precedes the environment lookup and the round trip. Unlike `SQLExecDirect`,
   which replaces the open cursor, `SQLPrepare` rejects it; the application must
   close the cursor first.
8. **Missing environment** -> `SQL_ERROR`/`08001` (inherited ANSI host check;
   no row on the reference table).
9. **Replace state and send.** `reset_execution()` (clears the cached row count
   and executed flag), `clear_prepared()`, clear the buffered result, and clear
   the IRD. This happens **before** the request, so a request failure leaves the
   statement idle, while a validation failure above leaves the prior state
   unchanged. Then send `PrepareRequest { connection_id, statement_id, query }`;
   the ARD is not touched, so its column bindings survive.
10. **Reply.**
    - `OperationResponse.success == true`: take `operation.result`
      (`unwrap_or_default`, so a non-query or unknown statement has no columns),
      materialize the IRD from `result.columns`, `mark_prepared(query,
      result.columns)`, and return `SQL_SUCCESS`. No cursor is opened and no row
      count is cached.
    - `success == false`: mapped through `handle_operation` (its SQLSTATE,
      `HY000` when blank).
    - An unexpected response body -> `SQL_ERROR`/`HY000`.
    - A transport failure -> `SQL_ERROR`/`08S01` and `env.shutdown()`.
11. **Return.** `SQL_SUCCESS`, `SQL_ERROR`, or `SQL_INVALID_HANDLE` only. The
    reference's `SQL_SUCCESS_WITH_INFO` and `SQL_STILL_EXECUTING` are
    unreachable here (no informational record and no async).

The observable prepared state: `SQLNumResultCols` reports the IRD count (0 for a
prepared non-query or unknown statement); `SQLDescribeCol`/`SQLColAttribute`
read the prepared IRD; `SQLRowCount` is `HY010`; `SQLFetch`/`SQLGetData` are
`HY010` because no cursor exists. A second prepare replaces the query and IRD;
`SQLExecute` can run the prepared query while keeping the prepared state.

Out of scope: data-at-execution and output parameters, async/cancel, query
timeouts, client-side statement rewriting/escape-sequence translation,
`SQLMoreResults`, positioned update/delete, and server-side syntax validation
(the sidecar owns it; the mock defers unknown SQL).

## Scenarios

No `ScenarioDefinition` is added: the behavior is host-local at the entrypoint,
the sidecar sees the same `prepare` frame, and no SQL Server capture is
available. Each row below is a host test scenario, classified for replay.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `prepare_w_utf16_select_installs_ird` | A UTF-16 golden SELECT with `SQL_NTS` prepares; the report echoes the exact text; the IRD has 2 columns and no cursor or row count exists. | none / portable (driver-owned; no capture exists) | ABI 1 |
| `prepare_w_non_query_zero_columns` | A prepared non-query installs an empty IRD and reports 0 columns. | none / portable | ABI 2 |
| `prepare_w_explicit_prefix_excludes_tail` | `TextLength` counts `SQLWCHAR`s: an explicit 8 selects `SELECT 1` from `SELECT 1 -- ignored` and the report echoes only the prefix. | none / portable | ABI 3 |
| `prepare_w_nts_stops_at_nul` | `SQL_NTS` stops at the first NUL unit; trailing units after it never reach the sidecar. | none / portable | ABI 4 |
| `prepare_w_non_ascii_text` | A non-ASCII query is echoed exactly (`café`), proving the UTF-16 decode is lossless. | none / portable | ABI 5 |
| `prepare_w_empty_text` | An empty string with `SQL_NTS` is forwarded, not rejected, and succeeds (ANSI `prepare_empty_string` parity). | none / portable | ABI 6 |
| `prepare_w_null_text` | A null pointer is `HY009`; the null check precedes the length check (a null with `-5` is still `HY009`). | none / portable (ANSI `prepare_null_string` is flex/portable) | ABI 7 |
| `prepare_w_zero_length` | A non-null text with `TextLength` 0 is `HY090`; no frame is sent. | none / portable | ABI 8 |
| `prepare_w_negative_length` | A negative `TextLength` other than `SQL_NTS` is `HY090`; no frame is sent. | none / portable (host-enforced; ANSI `prepare_negative_length` is flex/dm) | ABI 9 |
| `prepare_w_length_above_host_bound` | An explicit length above `MAX_STATEMENT_UNITS` is `HY000` without reading the buffer; a length above the old 524,288-unit cap but at or below `MAX_STATEMENT_UNITS` succeeds. | none / portable | ABI 10 |
| `prepare_w_replaces_prepared_state` | A second prepare replaces the first query and IRD (2 columns -> 1), matching `prepare_twice`. | none / portable | ABI 11 |
| `prepare_w_keeps_ard_bindings` | A column bound before prepare is still written by execute+fetch; the ARD survives. | none / portable | ABI 12 |
| `prepare_w_open_cursor_rejected` | An executed, unfetched or fetched cursor is `24000` before any request (unlike `SQLExecDirect`); closing the cursor makes the statement preparable. | none / portable (ANSI captures are flex/dm) | ABI 13 |
| `prepare_w_invalid_handle` | A null STMT, a freed STMT, and a statement after `SQLDisconnect` are `SQL_INVALID_HANDLE`. | none / dm (reference-only; the DM gates it before the driver) | ABI 14 |
| `prepare_w_sidecar_rejection` | A `prepare-fail` sidecar state (`42S02`) maps through `handle_operation`; the statement is left idle. | none / portable | ABI 15 |
| `prepare_w_transport_failure` | A transport failure is `08S01` and shuts the sidecar down. | none / portable | inherited (`statement_prepare`; ANSI) |
| `prepare_w_missing_environment` | A missing environment is inherited `08001`; no reference row. | none / portable (inherited; not exercised) | inherited (shared ANSI path; not exercised) |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change. The ANSI captures that do
exist classify `prepare_null_string` and `prepare_empty_string` as flex/portable;
`prepare_negative_length`, `prepare_after_open_cursor*`, and
`prepare_after_exec_direct` as flex/dm; and `prepare_null_handle` as flex/dm.
The wide host scenarios exercise the driver directly, so each is classified by
whether the host owns the behavior, with the capture classification noted.

## Expected outcomes

| Call | Condition | Return | SQLSTATE | Observable |
|---|---|---|---|---|
| `SQLPrepareW` | two-column golden SELECT, `SQL_NTS` | `SQL_SUCCESS` | — | one `request prepare`; report echo exactly the query; `SQLNumResultCols` 2; column 2 `name`/WVARCHAR(64); `SQLRowCount` `HY010`; `SQLFetch` `HY010` |
| `SQLPrepareW` | `set nocount on`, `SQL_NTS` | `SQL_SUCCESS` | — | report echo; `SQLNumResultCols` 0 |
| `SQLPrepareW` | `SELECT 1 -- ignored`, `TextLength` 8 | `SQL_SUCCESS` | — | report echo `SELECT 1` |
| `SQLPrepareW` | query then `\0` then trailing units, `SQL_NTS` | `SQL_SUCCESS` | — | report echo is the prefix only |
| `SQLPrepareW` | query with ` -- café`, `SQL_NTS` | `SQL_SUCCESS` | — | report echo exact, including `café` |
| `SQLPrepareW` | empty UTF-16 buffer, `SQL_NTS` | `SQL_SUCCESS` | — | report echo empty; `SQLNumResultCols` 0 |
| `SQLPrepareW` | null pointer, `TextLength` -5 | `SQL_ERROR` | `HY009` | no new `request prepare` |
| `SQLPrepareW` | non-null text, `TextLength` 0 | `SQL_ERROR` | `HY090` | no new `request prepare` |
| `SQLPrepareW` | non-null text, `TextLength` -5 | `SQL_ERROR` | `HY090` | no new `request prepare` |
| `SQLPrepareW` | non-null buffer, `TextLength` 524,289 (above the old 524,288-unit cap, at or below `MAX_STATEMENT_UNITS`) | `SQL_SUCCESS` | — | one new `request prepare`; the text is read and echoed |
| `SQLPrepareW` | non-null small buffer, `TextLength` 33,521,665 (above `MAX_STATEMENT_UNITS`) | `SQL_ERROR` | `HY000` | no new frame; buffer never read |
| `SQLPrepareW` | prepare 2-column, then 1-column query | `SQL_SUCCESS` | — | `SQLNumResultCols` 2 then 1 |
| `SQLPrepareW` | bind col 1, prepare, `SQLExecute`, `SQLFetch` | `SQL_SUCCESS` | — | bound `SQL_C_SLONG` is 1, indicator 4 (ARD kept) |
| `SQLPrepareW` | `SQLExecDirect` opens a cursor, then prepare | `SQL_ERROR` | `24000` | no new `request prepare`; prepare succeeds after `SQLCloseCursor`; a fetched cursor is also `24000` |
| `SQLPrepareW` | `MOCK_SIDECAR_MODE=prepare-fail`, `MOCK_SIDECAR_SQLSTATE=42S02` | `SQL_ERROR` | `42S02` | one `request prepare`; `SQLNumResultCols` `HY010` (statement idle) |
| `SQLPrepareW` | null / freed STMT, or statement after disconnect | `SQL_INVALID_HANDLE` | — | no diagnostic |
| `SQLPrepareW` | transport failure | `SQL_ERROR` | `08S01` | sidecar shut down; inherited ANSI tier |
| `SQLPrepareW` | unexpected response body | `SQL_ERROR` | `HY000` | inherited shared path |
| `SQLPrepareW` | missing environment | `SQL_ERROR` | `08001` | inherited; no reference row, not exercised |

The statement-text reader is covered by the new `strings.rs` unit tests (see
Unit tests); the existing `wide_*` tests remain for the other input strings.

## Test plan

### `sdk/abi-tests/tests/statement_execution.rs::prepare_w_through_the_dll`

Mirror `exec_direct_w_through_the_dll` (same `CONFIG_ENV_LOCK`, temporary
`driver.properties`, mock sidecar, env/attr/DBC/STMT allocation and cleanup) and
the ANSI `prepare_through_the_dll` assertions. Add:

- `type PrepareWFn = unsafe extern "system" fn(SqlHandle, *mut u16, i32) -> SqlReturn;`
- reuse `wide(text)` (`common/mod.rs::wide`), `diagnostic_state` (`common/mod.rs::diagnostic_state`),
  and the existing `NumResultColsFn`, `DescribeColFn`, `FetchFn`, `GetDataFn`,
  `CloseCursorFn`, `RowCountFn`, `ExecuteFn`, and `BindColFn` aliases.

Before allocating the environment, set `MOCK_SIDECAR_REPORT` to a temp file and
`MOCK_SIDECAR_SQLSTATE=42S02`; the mock inherits both at spawn. Remove
`MOCK_SIDECAR_MODE`, `MOCK_SIDECAR_SQLSTATE`, `MOCK_SIDECAR_REPORT`, and
`FLEX_ODBC_CONFIG` after freeing the handles, under `CONFIG_ENV_LOCK`.

#### Report channel

The mock appends two lines per prepare frame: the generic `request prepare`
(written for every frame) and, only on success, the text oracle
`prepare <connection_id> <statement_id> <query>`
(`test-harness/src/bin/mock_sidecar.rs:2154-2165`). Read it as:

- **Frame counter:** count lines equal to `request prepare`. Use it to assert
  that a validation or open-cursor failure sent no frame, and that a success or
  a sidecar rejection sent exactly one.
- **Text oracle:** filter lines starting with `prepare ` (this excludes
  `request prepare`), take the last, and parse the query field with
  `splitn(4, ' ').nth(3)`. That yields the decoded UTF-16 text, including
  non-ASCII, because the protocol `string` is UTF-8. Do not hard-code the
  connection or statement id; parse past them. For an empty query the line ends
  with a space and the field is `""`.

Assertions, in this order (one connected DBC, one STMT reused where the scenario
allows; do the `prepare-fail` phase in a second environment):

1. `wide("select customer_id, name from customers order by customer_id")`,
   `SQL_NTS` -> `SQL_SUCCESS`; exactly one new `request prepare`; the last echoed
   query equals the exact text; `SQLNumResultCols` 2; `SQLDescribeCol` column 2
   is `name`, length 4, type `SQL_WVARCHAR` (-9), size 64, 0 decimals, no nulls;
   `SQLRowCount` -> `SQL_ERROR`, `diagnostic_state` `HY010`; `SQLFetch` ->
   `SQL_ERROR`, `HY010`.
2. `wide("set nocount on")`, `SQL_NTS` -> `SQL_SUCCESS`; `SQLNumResultCols` 0;
   echo exact.
3. Buffer `wide("SELECT 1 -- ignored")` with `TextLength` = 8 ->
   `SQL_SUCCESS`; echo field `SELECT 1`.
4. Buffer units for the query then `\0` then ` where 1 = 0`, `SQL_NTS` ->
   `SQL_SUCCESS`; echo field is the query prefix only.
5. `wide("select customer_id, name from customers order by customer_id -- café")`,
   `SQL_NTS` -> `SQL_SUCCESS`; echo field equals the exact string, including
   `café`.
6. Empty UTF-16 buffer (just the NUL) with `SQL_NTS` -> `SQL_SUCCESS`; echo
   field `""`; `SQLNumResultCols` 0.
7. Null `StatementText` with `TextLength` `-5` -> `SQL_ERROR`,
   `diagnostic_state` `HY009`; the `request prepare` count does not change.
8. Non-null `wide("select 1")`, `TextLength` 0 -> `SQL_ERROR`, `HY090`; frame
   count unchanged.
9. Non-null `wide("select 1")`, `TextLength` `-5` -> `SQL_ERROR`, `HY090`;
   frame count unchanged.
10. Above-old-cap success: a buffer of 524,289 `SQLWCHAR` units (one above the
    old 524,288-unit `MAX_STRING_UNITS` cap, at or below `MAX_STATEMENT_UNITS`)
    with `TextLength` 524,289 -> `SQL_SUCCESS`; one new `request prepare`
    frame; the echoed query has the expected length. Above-new-cap rejection: a
    non-null small buffer with `TextLength` `33_521_665` (above
    `MAX_STATEMENT_UNITS`) -> `SQL_ERROR`, `HY000`; frame count unchanged; the
    buffer is not read.
11. Prepare the two-column query, then
    `wide("select credit_limit from customers order by customer_id")` ->
    `SQL_SUCCESS`; `SQLNumResultCols` 2 then 1 (query and IRD replaced).
12. Allocate a second STMT on the same DBC and bind column 1
    (`SQL_C_SLONG`, `i32` value and `isize` indicator) while it is idle; the
    column check is deferred. Prepare the two-column query with `SQLPrepareW`,
    `SQLExecute`, `SQLFetch` -> `SQL_SUCCESS`, the `i32` is 1 and the indicator
    is 4 (the ARD survived the prepare). Free the second STMT.
13. `SQLExecDirect` the two-column query (ANSI) to open a cursor; then
    `SQLPrepareW` -> `SQL_ERROR`, `24000`, and the frame count is unchanged.
    `SQLFetch` once, prepare again -> `24000`. `SQLCloseCursor` -> `SQL_SUCCESS`,
    then prepare -> `SQL_SUCCESS` and one new frame.
14. A null STMT, a freshly allocated then freed STMT -> `SQL_INVALID_HANDLE`;
    allocate a STMT while connected, `SQLDisconnect`, then `SQLPrepareW` ->
    `SQL_INVALID_HANDLE` (no diagnostic for any). Free the DBC and ENV; the live
    statements were invalidated by the disconnect.
15. Sidecar rejection: set `MOCK_SIDECAR_MODE=prepare-fail`, allocate a new
    ENV/DBC/connect/STMT, and prepare the two-column query -> `SQL_ERROR`,
    `diagnostic_state` `42S02`; exactly one `request prepare`; then
    `SQLNumResultCols` -> `SQL_ERROR`, `HY010` (the statement was reset to idle
    before the request). Free the STMT/DBC/ENV. Clear `MOCK_SIDECAR_MODE`.

Transport failure (`08S01`) and the missing-environment `08001` stay in the ANSI
SDK tier (`test-harness/tests/statement_prepare.rs`); do not add a mock mode or
a new helper for them. The ANSI above-old-cap/above-new-cap cases are in
`test-harness/tests/statement_prepare.rs` (see "ANSI tests this spec mirrors").
The mock models prepare metadata only for golden query
cases: `known_result` returns columns for the two-column and credit-limit replay
queries, and `None` for a non-golden query. Use those for the IRD assertions; a
modeled-only fallback such as the `order by customer_id` one-column shape
prepares with 0 columns in the mock.

### Unit tests

`sdk/src/odbc/ffi/strings.rs` gains statement-text reader unit tests; the
constants live in `sdk/src/odbc/statement_text.rs`. The
reader is cap-parameterized (e.g., private `read_bytes_with_cap` /
`read_wide_units_with_cap` helpers) so the `SQL_NTS` scan bound is tested
without a 67 MB buffer. Cover, for both ANSI and wide forms:

- the constants: `STATEMENT_HEADROOM` = 65,536, `MAX_STATEMENT_BYTES` =
  67,043,328, `MAX_STATEMENT_UNITS` = 33,521,664, and `MAX_STATEMENT_BYTES ==
  MAX_MESSAGE_SIZE - STATEMENT_HEADROOM`;
- an explicit length above the cap -> `StringTooLong` without reading the
  buffer (a small cap and a tiny buffer suffice);
- a `SQL_NTS` scan that reaches the cap without a NUL -> `StringTooLong`;
- a `SQL_NTS` scan that finds a NUL before the cap -> success;
- an explicit length at the cap -> success;
- a negative length other than `SQL_NTS` -> `InvalidLength`;
- a null pointer -> empty.

The existing `wide_*` tests remain for the other input strings, which keep
`MAX_STRING_BYTES` / `MAX_STRING_UNITS` and `HY090`.

### ANSI tests this spec mirrors

- `sdk/abi-tests/tests/statement_execution.rs::prepare_through_the_dll`:
  null text `HY009`; `-5` `HY090`; a two-column prepare installs 2 IRD columns;
  `set nocount on` reports 0; `SQLExecDirect` over the statement then prepare is
  `24000`; `SQLCloseCursor` makes it preparable; null handle and disconnect are
  `SQL_INVALID_HANDLE`.
- `test-harness/tests/statement_prepare.rs::statement_prepare`: the same
  validation, prepared metadata (`name`/WVARCHAR/64), no row count or cursor
  (`HY010`), `SQLCloseCursor` `24000`, replacement, `SQLExecDirect` replacing
  the prepared state, the explicit-length prefix reaching the sidecar via the
  `prepare` report line, the fetched-cursor `24000`, `prepare-fail` mapping, and
  transport `08S01`. Add the ANSI cap cases: a 1,048,577-byte statement (one
  above the old `MAX_STRING_BYTES` cap, at or below `MAX_STATEMENT_BYTES`) ->
  `SQL_SUCCESS`; a small buffer with `TextLength` above `MAX_STATEMENT_BYTES`
  (e.g., `67_043_329`) -> `SQL_ERROR`/`HY000`, no new frame (report line count
  unchanged), buffer unread.
- Captured replay scenarios (unchanged): `prepare_empty_string`,
  `prepare_execute_valid_select`, `prepare_explicit_length`, `prepare_twice`,
  `prepare_after_close_cursor`, `prepare_on_disconnected_connection`; and the
  `dm`/capture-only ones listed in the replay plan.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `function_baseline_replay.rs`, and `KNOWN_CALLS`
  are unchanged; the replay runner keeps driving ANSI `SQLPrepare` only.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set).
- Every existing `prepare_*` scenario keeps its current outcome:
  - green (flex/portable): `prepare_after_close_cursor`, `prepare_empty_string`,
    `prepare_execute_valid_select`, `prepare_explicit_length`,
    `prepare_null_string`, `prepare_on_disconnected_connection`, `prepare_twice`.
  - never replayed (`dm`): `prepare_negative_length`, `prepare_after_exec_direct`,
    `prepare_after_open_cursor`, `prepare_after_open_cursor_no_fetch`,
    `prepare_null_handle`; `prepare_invalid_sql` is `capture-only`/`server`.
  `SQLPrepareW` does not change any capture or host result.
- `PENDING_REPLAY` entries this spec adds or removes: none.
  `set_env_attr_invalid_attribute`, `connect_empty_connection_string`, and
  `diag_rec_iteration` are unchanged; `SQLPrepareW` does not touch their capture
  or host result.
- Assertions: direct `assert_eq!` for the return code, `diagnostic_state` for
  the SQLSTATE, the `request prepare` frame count, the echoed query field parsed
  from the last `prepare ` report line (the text oracle, including non-ASCII),
  and `SQLNumResultCols`/`SQLDescribeCol`/`SQLRowCount`/`SQLFetch`/
  `SQLExecute`/`SQLBindCol` for the prepared-state effect. No `step_matches`
  changes.

## Shared-file updates (coder)

- `sdk/abi-tests/exported-symbols.txt`: add `"SQLPrepareW"` beside
  `"SQLPrepare"`. `sdk/abi-tests/tests/export_table.rs` compares the actual DLL
  export table against this shared list in both directions, and
  `scripts/test.ps1` reads the same list; there is no `EXPORTED` array or
  script export array to grow. `exports_all_entrypoints` then covers the
  symbol. Add `PrepareWFn` and `prepare_w_through_the_dll`.
- `scripts/test.ps1`: no change; it reads the shared `exported-symbols.txt`
  list and compares the actual export table in both directions.
- `docs/developer/conformance-matrix.md`: title "the 39 exports" -> "the 40 exports"
  (line 1); add a `SQLPrepareW` row beside `SQLExecDirectW` (line 36):
  UTF-16LE `StatementText`, `SQLWCHAR`-counted `TextLength`, null text `HY009`
  (checked before the length), bad length `HY090`, an open cursor `24000` before
  any request (unlike `SQLExecDirect`), the IRD installed with no cursor and no
  row count while the ARD is kept, the shared sidecar mapping/`08S01`, no output
  arguments, reference-derived, ABI `prepare_w_through_the_dll`, unit
  `strings.rs::wide_*`; and extend the no-capture note (line 90) to name
  `SQLPrepareW`.
- `docs/handoff.md`: "Implemented surface: 39 exports" -> 40 and add
  `SQLPrepareW` to the surface list (lines 29-36); "three Phase 5 wide
  entrypoints" -> four, adding `SQLPrepareW` (lines 38-39); keep "the remaining
  wide entrypoints remain".
- `DEVELOPMENT.md`: "the 39 exports" -> 40 (line 175); the ABI row's test count
  `22` -> `23` (line 144). Unit-test counts do not change (no new unit tests).
- `docs/archive/roadmap.md`: the Phase 5 ledger line (line 713) gains the wide
  `SQLPrepareW` beside `SQLDriverConnectW`, `SQLConnectW`, and `SQLExecDirectW`.
- `sdk/src/odbc/ffi/mod.rs`: add `SQLPrepareW` to the `statement` re-export list
  (lines 32-37; `SQLPrepare` is already there).
- `sdk/src/odbc/functions.rs`: **no change.** `SQL_API_SQLPREPARE` (id 19) is
  already `supported = true` at line 97 and covers both the ANSI and wide
  symbols; the W export is a new symbol, not a new id.
- `test-harness/tests/connection_get_functions.rs`: keep
  `assert_eq!(set_bits, 38)` (line 146); update the comment to "40 exported
  symbols over 36 supported ids (the four W symbols share ids 7, 11, 19, and
  41)".
- No baseline, generated CSV, proto, sample, or replay-runner changes. No
  `sdk/` behavior change beyond the new `SQLPrepareW` export in
  `sdk/src/odbc/ffi/statement.rs`.

## Resolved decisions / deferred

1. **Units: WCHAR counts.** `TextLength` is a `SQLWCHAR` (16-bit word) count.
   The Unicode Function Arguments page lists `SQLPrepare` and defines
   count-of-characters as WCHAR for Unicode functions; the page's explicit
   `SQLExecDirectW` example is the same convention. This is not the
   `SQL_C_WCHAR` target-buffer byte convention in `docs/archive/deferred.md`.
2. **Null text: `HY009`, checked first.** A null `StatementText` is `HY009`
   regardless of `TextLength`; the entrypoint's null check precedes the length
   check and the shared reader. The reference marks it (DM), but the landed ANSI
   host enforces it and the capture `prepare_null_string` is flex/portable
   `HY009`; parity requires the same.
3. **Bad length: `HY090`.** `TextLength <= 0` other than `SQL_NTS` is `HY090`,
   including explicit 0; a negative other than `SQL_NTS` is `HY090`. This is the
   reference's `HY090` clause enforced by the landed ANSI host; the SDK test
   asserts both. The ANSI capture `prepare_negative_length` is flex/dm, but the
   host (and the direct-FFI ABI test) still produce `HY090`.
4. **Empty text: forwarded, not rejected.** A non-null empty string with
   `SQL_NTS` passes validation and is prepared as an empty query; the sidecar
   owns the result. The ANSI capture `prepare_empty_string` is `SQL_SUCCESS`;
   the mock returns `SQL_SUCCESS` with no columns. Explicit `TextLength` 0 is
   `HY090` (decision 3).
5. **Open cursor: `24000` before any request.** The landed `SQLPrepare` rejects
   `stmt.result.is_some()`, fetched or not, after text validation and before the
   environment lookup and the round trip. This is the reference's `24000` row and
   the opposite of `SQLExecDirect`, which replaces the cursor. The ANSI captures
   `prepare_after_exec_direct`, `prepare_after_open_cursor`, and
   `prepare_after_open_cursor_no_fetch` record `24000` (flex/dm).
6. **A successful prepare replaces state and keeps the ARD.** It sends
   `PrepareRequest`, materializes the IRD from `operation.result` (empty for a
   non-query or unknown statement), records the prepared query and columns,
   resets the executed state and row count, and clears the buffered result; it
   opens no cursor and caches no row count. The ARD is untouched, so
   `SQLBindCol` bindings persist.
7. **A failed request leaves the statement idle.** Because `reset_execution`,
   `clear_prepared`, the result clear, and the IRD clear run before the request,
   a sidecar rejection or transport failure leaves no prepared query and no IRD
   (`SQLNumResultCols` -> `HY010`). A validation failure above leaves the prior
   state unchanged. This matches the landed ANSI comments.
8. **Server-side validation is deferred.** The host does not parse SQL. A backend
   that rejects at prepare supplies the state through `handle_operation`; the
   reference's syntax/access/object-error rows (`42000`, `42S02`, and the
   `21S0x`/`42Sxx`/`3D000`/`3F000`/`22018`/`22019`/`22025` rows) are reachable
   only that way. The mock's `prepare-fail` supplies `42S02` in the test; unknown
   SQL still prepares successfully, matching the capture `prepare_invalid_sql`.
9. **`SQL_SUCCESS_WITH_INFO`, `SQL_STILL_EXECUTING`, `HY010`, `HY008`,
   `HY117`, `IM001`, `IM017`, `IM018`, `HYC00`, `HYT00`, `HYT01`, `HY001`, and
   `HY013` are unreachable from this host slice.** No informational record, no
   async, no timeout, no attribute substitution, no allocation injection. No
   scenario asserts them.
10. **Inherited `08001`.** The shared ANSI path sets `08001` for a missing
    environment; the `SQLPrepare` table has no `08001` row. This is pre-existing
    ANSI behavior, not introduced or changed by the wide form, and no new
    scenario asserts it.
11. **Length above `MAX_STATEMENT_UNITS` maps to `HY000`.** Statement text has
    its own caps derived from the 64 MiB gRPC message bound minus 64 KiB
    envelope headroom (`MAX_STATEMENT_BYTES` = 67,043,328 bytes,
    `MAX_STATEMENT_UNITS` = 33,521,664 units). An explicit length above the cap
    or a `SQL_NTS` scan that reaches the cap without a NUL is `StringTooLong` ->
    `SQL_ERROR`/`HY000` (GeneralError), not `HY090`; the buffer is not read for
    an explicit over-cap length. A negative length other than `SQL_NTS` stays
    `HY090`, and a null pointer stays `HY009`. The final encoded-request check
    (`OversizeRequest`) remains authoritative and already maps to `HY000`.

## Open questions

1. `08001` for a missing environment has no `SQLPrepare` row; the prior wide
   specs leave the same inherited ANSI behavior in place. Confirm it stays
   inherited rather than being remapped in this slice. (No capture conflict:
   there is no wide capture.)
2. No capture exists for `SQLPrepareW`; the mock's `prepare` echo is the only
   text-level oracle. That is sufficient for this entrypoint (unlike
   `SQLExecDirectW`, whose text the mock does not echo).

## Conflicts / pending

- None. No reference/capture conflict: the existing ANSI `prepare_*` captures
  agree with the reference and the landed host, and there is no capture for the
  wide entrypoint.
