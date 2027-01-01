# Diagnostic completeness: SQLSTATE sanitization, record ranking, SQLSTATE classes, and message prefix (Phase 10 Part 6)

## Reference

- [SQLGetDiagRec function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagrec-function?view=sql-server-ver17)
- [SQLGetDiagField function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetdiagfield-function?view=sql-server-ver17)
  (`Sequence of Status Records`, `SQL_DIAG_MESSAGE_TEXT`, `SQL_DIAG_SQLSTATE`,
  `RecNumber`/`BufferLength`/`StringLengthPtr`)
- [Diagnostic Messages](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/diagnostic-messages?view=sql-server-ver17)
- [SQLGetInfo function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
  (`SQL_MAX_STATEMENT_LEN`, Returns, SQLSTATE table)
- [SQLExecDirect function](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlexecdirect-function?view=sql-server-ver17)
  (Returns, SQLSTATE table `HY090` and `08S01` rows)
- [Appendix A: ODBC Error Codes](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17)
  (class rule; `08001`, `08S01`, `28000` rows)

This is a **reference-derived spec**. Diagnostics are host-local per-handle
records (`sdk/src/odbc/diag.rs`); no SQL Server capture exists for the
remaining Phase 10 Part 6 items and CI has no SQL Server, so no
`ScenarioDefinition` is added
(`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md` is the
precedent), `REQUIRED_SCENARIOS` and
`test-data/expected/function-baselines.json` are unchanged, and the
capture-based replay set is unchanged. The test of record is the direct-FFI ABI
tests in `sdk/abi-tests/tests/diagnostics.rs` (plus the existing statement-cap
ABI tests in `sdk/abi-tests/tests/statement_execution.rs`) and the unit tests
in `sdk/src/odbc/diag.rs`, `sdk/src/odbc/ffi/diagnostics.rs`,
`sdk/src/odbc/ffi/strings.rs`, `sdk/src/odbc/connect.rs`,
`sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/ffi/env.rs`, and
`sdk/src/odbc/ffi/statement/fetch.rs`.

Target items (Phase 10 Part 6, agreed findings C4-8, C4-10, C4-11, C4-12,
C4-14):

- **D2 (C4-8)** — SQLSTATE sanitization and class/return-code consistency
  (`sanitize_state`, raw value kept in the message).
- **D4 (C4-10)** — diagnostic record ranking, eviction, `SQL_ERROR` precedence,
  and the `SQLExtendedFetch` row-group order.
- **D5 (C4-11)** — SQLSTATE class on connect auth failure and
  `InfoError::NoEnvironment`.
- **D6 (C4-12)** — `[vendor][component]` / `[vendor][component][data source]`
  message prefix and whole-character ANSI truncation of diagnostic text.
- **B1 (C4-14)** — verify `SQL_MAX_STATEMENT_LEN` and the over-cap statement
  state; already satisfied by commit `39760752` (#817), not re-implemented.

D3 (`SQLGetDiagField` remaining fields) was already completed by
`sql-get-diag-field-record-fields`
(`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`) and is not
redone here. B2 (the systemic `write_bytes` DBCS truncation split) is already
recorded and is not reopened here. No protocol frame, field, or capability
changes.

## Reference digest

Verbatim from the pages above (quoted excerpts already carried verbatim in
`docs/test-specs/phase-5/sql-get-diag-rec-w.md`,
`docs/test-specs/phase-5/sql-get-diag-field-record-fields.md`,
`docs/test-specs/phase-4/sql-get-info.md`,
`docs/test-specs/phase-0/sql-exec-direct.md`, and
`docs/test-specs/phase-10/multi-driver-key.md`). Do not paraphrase.

### SQLGetDiagRec — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, SQL\_NO\_DATA, or
SQL\_INVALID\_HANDLE.

### SQLGetDiagRec — Diagnostics

**SQLGetDiagRec** does not post diagnostic records for itself. It uses the
following return values to report the outcome of its own execution:

- SQL\_SUCCESS: The function successfully returned diagnostic information.
- SQL\_SUCCESS\_WITH\_INFO: The \**MessageText* buffer was too small to hold the
  requested diagnostic message. No diagnostic records were generated. To
  determine that a truncation occurred, the application must compare
  *BufferLength* to the actual number of bytes available, which is written to
  \**TextLengthPtr*.
- SQL\_INVALID\_HANDLE: The handle indicated by *HandleType* and *Handle* was not
  a valid handle.
- SQL\_ERROR: One of the following occurred:
  - *RecNumber* was negative or 0.
  - *BufferLength* was less than zero.
  - When using asynchronous notification, the asynchronous operation on the
    handle was not complete.
- SQL\_NO\_DATA: *RecNumber* was greater than the number of diagnostic records
  that existed for the handle specified in *Handle.* The function also returns
  SQL\_NO\_DATA for any positive *RecNumber* if there are no diagnostic records
  for *Handle*.

### SQLGetDiagRec — argument rules

*RecNumber* [Input] Indicates the status record from which the application
seeks information. Status records are numbered from 1.

*SQLState* [Output] Pointer to a buffer in which to return a five-character
SQLSTATE code (and terminating NULL) for the diagnostic record *RecNumber*. The
first two characters indicate the class; the next three indicate the subclass.
This information is contained in the SQL\_DIAG\_SQLSTATE diagnostic field.

*MessageText* [Output] Pointer to a buffer in which to return the diagnostic
message text string. This information is contained in the
SQL\_DIAG\_MESSAGE\_TEXT diagnostic field. For the format of the string, see
[Diagnostic Messages](../develop-app/diagnostic-messages).

If *MessageText* is NULL, *TextLengthPtr* will still return the total number of
characters (excluding the null-termination character for character data)
available to return in the buffer pointed to by *MessageText*.

*BufferLength* [Input] Length of the \**MessageText* buffer in characters. There
is no maximum length of the diagnostic message text.

*TextLengthPtr* [Output] Pointer to a buffer in which to return the total number
of characters (excluding the number of characters required for the
null-termination character) available to return in *\*MessageText*. If the
number of characters available to return is greater than *BufferLength*, the
diagnostic message text in *\*MessageText* is truncated to *BufferLength* minus
the length of a null-termination character.

### SQLGetDiagField — record fields (verbatim rows)

| DiagIdentifier | Return type | Returns |
| --- | --- | --- |
| SQL\_DIAG\_MESSAGE\_TEXT | SQLCHAR \* | An informational message on the error or warning. This field is formatted as described in [Diagnostic Messages](../develop-app/diagnostic-messages). There is no maximum length to the diagnostic message text. |
| SQL\_DIAG\_SQLSTATE | SQLCHAR \* | A five-character SQLSTATE diagnostic code. For more information, see [SQLSTATEs](../develop-app/sqlstates). |

### SQLGetDiagField — argument rules

*RecNumber* [Input] Indicates the status record from which the application
seeks information. Status records are numbered from 1. If the *DiagIdentifier*
argument indicates any field of the diagnostics header, *RecNumber* is ignored.
If not, it should be more than 0.

*BufferLength* [Input] If *DiagIdentifier* is an ODBC-defined field and
\**DiagInfoPtr* is an integer, *BufferLength* is ignored. If the value in
*\*DiagInfoPtr* is a Unicode string (when calling **SQLGetDiagFieldW**), the
*BufferLength* argument must be an even number.

*StringLengthPtr* [Output] Pointer to a buffer in which to return the total
number of bytes (excluding the number of bytes required for the null-termination
character) available to return in \**DiagInfoPtr*, for character data. If the
number of bytes available to return is greater than or equal to *BufferLength*,
the text in \**DiagInfoPtr* is truncated to *BufferLength* minus the length of a
null-termination character.

### SQLGetDiagField — Sequence of Status Records

> If there are two or more status records, the sequence of the records is determined first by row number. The following rules apply to determining the sequence of diagnostic records by row:
>
> - Records that do not correspond to any row appear in front of records that correspond to a particular row, because SQL_NO_ROW_NUMBER is defined to be -1.
> - Records for which the row number is unknown appear in front of all other records, because SQL_ROW_NUMBER_UNKNOWN is defined to be -2.
> - For all records that pertain to specific rows, records are sorted by the value in the SQL_DIAG_ROW_NUMBER field. All errors and warnings of the first row affected are listed, and then all errors and warnings of the next row affected, and so on.

Within a row the page ranks records **errors first, class 02 second, class 01
last**, with the first record the highest rank (the authority cited by agreed
finding C4-10), and states:

> SQLSTATEs defined by the Open Group CLI specification (classes 03 through HZ) outrank ODBC- and driver-defined SQLSTATEs.

### Diagnostic Messages

The message has one of two formats:

```
[vendor-identifier][ODBC-component-identifier]component-supplied-text
```

or

```
[vendor-identifier][ODBC-component-identifier][data-source-identifier]data-source-supplied-text
```

The reference states the **square brackets (`[ ]`) must be included**, and
describes the elements: `vendor-identifier` identifies the vendor,
`ODBC-component-identifier` identifies the ODBC component, `data-source-identifier`
identifies the data source, `component-supplied-text` is generated by the ODBC
component, and `data-source-supplied-text` is generated by the data source.

### SQLGetInfo — Returns

> SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_ERROR, or SQL\_INVALID\_HANDLE.

### SQLGetInfo — SQLSTATE (verbatim rows)

> When **SQLGetInfo** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an
> associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a
> *HandleType* of SQL\_HANDLE\_DBC and a *Handle* of *ConnectionHandle*. The
> following table lists the SQLSTATE values typically returned by **SQLGetInfo**
> and explains each one in the context of this function; the notation "(DM)"
> precedes the descriptions of SQLSTATEs returned by the Driver Manager. The
> return code associated with each SQLSTATE value is SQL\_ERROR, unless noted
> otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 01000 | General warning | Driver-specific informational message. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 01004 | String data, right truncated | The buffer \*\*InfoValuePtr* was not large enough to return all the requested information. Therefore, the information was truncated. The length of the requested information in its untruncated form is returned in \*\*StringLengthPtr*. (Function returns SQL\_SUCCESS\_WITH\_INFO.) |
| 08003 | Connection not open | (DM) The type of information requested in *InfoType* requires an open connection. Of the information types reserved by ODBC, only SQL\_ODBC\_VER can be returned without an open connection. |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY024 | Invalid attribute value | (DM) The *InfoType* argument was SQL\_DRIVER\_HSTMT, and the value pointed to by *InfoValuePtr* was not a valid statement handle. (DM) The *InfoType* argument was SQL\_DRIVER\_HDESC, and the value pointed to by *InfoValuePtr* was not a valid descriptor handle. |
| HY090 | Invalid string or buffer length | (DM) The value specified for argument *BufferLength* was less than 0. (DM) The value specified for *BufferLength* was an odd number, and *\*InfoValuePtr* was of a Unicode data type. |
| HY096 | Information type out of range | The value specified for the argument *InfoType* was not valid for the version of ODBC supported by the driver. |
| HYC00 | Optional field not implemented | The value specified for the argument *InfoType* was a driver-specific value that is not supported by the driver. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The connection timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

The SQLGetInfo page has **no `08001` row**; it has an `08S01` row.

### SQLGetInfo — SQL_MAX_STATEMENT_LEN (verbatim row)

| InfoType | Version | Description |
| --- | --- | --- |
| SQL\_MAX\_STATEMENT\_LEN | 2.0 | An SQLUINTEGER value that specifies the maximum length (number of characters, including white space) of a SQL statement. If there is no maximum length or its length is unknown, this value is set to zero. |

### SQLExecDirect — Returns

SQL\_SUCCESS, SQL\_SUCCESS\_WITH\_INFO, SQL\_NEED\_DATA, SQL\_STILL\_EXECUTING, SQL\_ERROR, SQL\_NO\_DATA, SQL\_INVALID\_HANDLE, or SQL\_PARAM\_DATA\_AVAILABLE.

### SQLExecDirect — SQLSTATE (verbatim rows used here)

> When **SQLExecDirect** returns either SQL\_ERROR or SQL\_SUCCESS\_WITH\_INFO, an associated SQLSTATE value can be obtained by calling **SQLGetDiagRec** with a *HandleType* of SQL\_HANDLE\_STMT and a *Handle* of *StatementHandle*. The following table lists the SQLSTATE values commonly returned by **SQLExecDirect** and explains each one in the context of this function; the notation "(DM)" precedes the descriptions of SQLSTATEs returned by the Driver Manager. The return code associated with each SQLSTATE value is SQL\_ERROR, unless noted otherwise.

| SQLSTATE | Error | Description |
| --- | --- | --- |
| 08S01 | Communication link failure | The communication link between the driver and the data source to which the driver was connected failed before the function completed processing. |
| HY000 | General error | An error occurred for which there was no specific SQLSTATE and for which no implementation-specific SQLSTATE was defined. The error message returned by **SQLGetDiagRec** in the *\*MessageText* buffer describes the error and its cause. |
| HY009 | Invalid use of null pointer | (DM) \**StatementText* was a null pointer. |
| HY090 | Invalid string or buffer length | (DM) The argument *TextLength* was less than or equal to 0 but not equal to SQL\_NTS. A parameter value, set with **SQLBindParameter**, was a null pointer, and the parameter length value was not 0, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter value, set with **SQLBindParameter**, was not a null pointer; the C data type was SQL\_C\_BINARY or SQL\_C\_CHAR; and the parameter length value was less than 0 but was not SQL\_NTS, SQL\_NULL\_DATA, SQL\_DATA\_AT\_EXEC, SQL\_DEFAULT\_PARAM, or less than or equal to SQL\_LEN\_DATA\_AT\_EXEC\_OFFSET. A parameter length value bound by **SQLBindParameter** was set to SQL\_DATA\_AT\_EXEC; the SQL type was either SQL\_LONGVARCHAR, SQL\_LONGVARBINARY, or a long data source-specific data type; and the SQL\_NEED\_LONG\_DATA\_LEN information type in **SQLGetInfo** was "Y". |
| HYT00 | Timeout expired | The query timeout period expired before the data source returned the result set. The timeout period is set through **SQLSetStmtAttr**, SQL\_ATTR\_QUERY\_TIMEOUT. |
| HYT01 | Connection timeout expired | The connection timeout period expired before the data source responded to the request. The timeout period is set through **SQLSetConnectAttr**, SQL\_ATTR\_CONNECTION\_TIMEOUT. |

`08001` is not a row of the SQLExecDirect table.

### Appendix A — ODBC error codes

Class rule (verbatim):

> The character string value returned for an SQLSTATE consists of a two-character class value followed by a three-character subclass value. A class value of "01" indicates a warning and is accompanied by a return code of SQL\_SUCCESS\_WITH\_INFO. Class values other than "01," except for the class "IM," indicate an error and are accompanied by a return value of SQL\_ERROR. The class "IM" is specific to warnings and errors that derive from the implementation of ODBC itself. The subclass value "000" in any class indicates that there is no subclass for that SQLSTATE. The assignment of class and subclass values is defined by SQL-92.

SQLSTATE rows (verbatim):

| SQLSTATE | Error | Can be returned from |
| --- | --- | --- |
| 08001 | Client unable to establish connection | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |
| 08S01 | Communication link failure | **SQLBrowseConnect** **SQLColumnPrivileges** **SQLColumns** **SQLConnect** **SQLCopyDesc** **SQLDescribeCol** **SQLDescribeParam** **SQLDriverConnect** **SQLExecDirect** **SQLExecute** **SQLExtendedFetch** **SQLFetch** **SQLFetchScroll** **SQLForeignKeys** **SQLGetConnectAttr** **SQLGetData** **SQLGetDescField** **SQLGetDescRec** **SQLGetFunctions** **SQLGetInfo** **SQLGetTypeInfo** **SQLMoreResults** **SQLNativeSql** **SQLNumParams** **SQLNumResultCols** **SQLParamData** **SQLPrepare** **SQLPrimaryKeys** **SQLProcedureColumns** **SQLProcedures** **SQLPutData** **SQLSetConnectAttr** **SQLSetDescField** **SQLSetDescRec** **SQLSetEnvAttr** **SQLSetStmtAttr** **SQLSpecialColumns** **SQLStatistics** **SQLTablePrivileges** **SQLTables** |
| 28000 | Invalid authorization specification | **SQLBrowseConnect** **SQLConnect** **SQLDriverConnect** |

`08001` is listed **only** for the three connect functions; `08S01` includes
`SQLGetInfo` and `SQLSetEnvAttr`; `28000` is listed for the three connect
functions only.

## Resolved decisions

All decisions resolved 2026-12-22.

### 1. D2 — `sanitize_state(raw, fallback) -> [u8; 5]`

Add to `sdk/src/odbc/diag.rs`:

```rust
pub const GENERAL_ERROR_STATE: [u8; SQL_STATE_LEN] = *b"HY000";
pub const GENERAL_WARNING_STATE: [u8; SQL_STATE_LEN] = *b"01000";

/// A raw SQLSTATE is accepted only as five ASCII bytes in `0-9A-Z`; the
/// class must match the record's severity (warning: `01`; error: not `01` or
/// `00`). Anything else returns `fallback`.
pub fn sanitize_state(raw: &str, fallback: [u8; SQL_STATE_LEN]) -> [u8; SQL_STATE_LEN];
```

Rules, in order:

1. A raw value is **well-formed** iff `raw.len() == 5` and every byte is
   `b'0'..=b'9'` or `b'A'..=b'Z'` (lowercase, spaces, NULs, over- and
   under-length values are not well-formed; the value is never uppercased,
   padded, or truncated).
2. **Warning fallback** (`fallback == 01000`): accept `raw` iff well-formed
   and its first two bytes are `01`; otherwise return `01000`.
3. **Error fallback** (`fallback == HY000`): accept `raw` iff well-formed and
   its first two bytes are neither `01` nor `00`; otherwise return `HY000`.
4. Any other `fallback` argument is treated like the error fallback (well-formed
   class neither `01` nor `00`) and returned unchanged when `raw` is rejected.
   Only the two constants above are used by the host.
5. **Raw value retained.** When the returned state differs from the raw value's
   first five bytes (or the raw value was not accepted), append the raw value
   to the record's message: the excerpt is `raw` cut to at most 32 bytes on a
   UTF-8 character boundary, and the message becomes
   `"<message> (raw SQLSTATE: <excerpt>)"`; when `<message>` is empty it is
   `"raw SQLSTATE: <excerpt>"`. The suffix is added before
   `bound_diagnostic_message`, so the existing control-character strip
   (removing everything except `\n` and `\t`) and the 4 KiB message bound apply
   to the result. When the raw state is accepted, the message is unchanged.
6. **Severity.** Every record is posted with an explicit severity:

   ```rust
   #[derive(Clone, Copy, Debug, PartialEq, Eq)]
   pub enum Severity { Error, Warning }
   ```

   - `DiagSink::set` is `Error` (return code `SQL_ERROR`, fallback `HY000`).
   - `DiagSink::set_warning` is `Warning` (return code
     `SQL_SUCCESS_WITH_INFO`, fallback `01000`).
   - `DiagSink::push(severity, state, native_error, message)` and
     `DiagSink::push_record(severity, record)` take the severity explicitly;
     `push` keeps its `impl Into<StateCode>` state parameter (the
     `test-harness/tests/sqlstate_diag.rs` signature check keeps passing).
   - `DiagSink::set_reply(diagnostics, fallback, return_code)`: the fallback
     record is `Warning` when `return_code == SQL_SUCCESS_WITH_INFO` and
     `Error` otherwise. Each record in the non-empty `diagnostics` list is
     sanitized by its own raw class: class `01` is `Warning`, everything else
     is `Error` (a sidecar error reply may carry warning records alongside
     error records; the list keeps both).
   - `DiagSink::push_reply(diagnostics, fallback)`: the fallback is `Warning`;
     list records are classified by raw class as in `set_reply`.
   - `DiagSink::set_records(records, return_code)`: each record is classified
     by its raw class (`01` → `Warning`, else `Error`); records already
     sanitized by an earlier sink call are unaffected.
   - `DiagRecord::from_reply(diagnostic)` keeps the raw state; sanitization
     happens when the record is inserted into a sink.
7. **`state_bytes` is removed or replaced**: no host path pads or truncates a
   SQLSTATE. `StateCode`/`DiagRecord.sql_state` always holds five accepted
   bytes. `StateCode::as_str` and `DiagRecord::state_str` no longer need to trim
   NUL padding (keeping the trim is harmless).
8. **Read paths.** `SQLGetDiagRec` copies all five stored bytes plus a NUL;
   `SQLGetDiagRecW` widens each raw byte to one `SQLWCHAR` (unchanged code, now
   guaranteed to be five valid bytes). `SQL_DIAG_SQLSTATE` reports the same
   sanitized five bytes.
9. On an invalid or class-mismatched raw state the record keeps the supplied
   native error and row/column/origin; only the SQLSTATE and message change.

### 2. D4 — ranking, eviction, return-code precedence, and `01S01`

- **Row number first, then rank.** Every record has a row key first: records
  with `SQL_ROW_NUMBER_UNKNOWN` (-2) sort first, then records not associated
  with a row (unset `0` or `SQL_NO_ROW_NUMBER` -1), then specific row numbers
  ascending. Within one row (and within the no-row and unknown groups) every
  record has a rank from its sanitized SQLSTATE class: rank 0 = error class
  (neither `01` nor `02` nor `00`), rank 1 = class `02`, rank 2 = class `01`
  (warning). Insertion is a **stable** row-number-then-rank insertion: the new
  record goes after all existing records with a smaller key and after existing
  records with the same key, so records of one row and rank keep their
  insertion order; the first record of a specific row is its highest rank. This
  applies to every insertion path: `push`, `push_record`, `set_records`,
  `set_reply`, and `push_reply`, so parameter-array, bulk, and `SQLSetPos`
  records that carry row/set numbers sort the same way. The full contract and
  scenarios are in the "Per-row diagnostic ordering, row numbers, and the fetch
  record cap" section of `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- **Eviction when full.** The default cap is `MAX_RECORDS = 16` for non-fetch
  operations (the fetch path raises it per operation; the contract is in the
  phase-9 section above). To make room before inserting a record when the sink
  already holds its cap:
  1. If any stored record is class `01` (warning rank), remove the **last
     (newest) stored warning in the current record order**.
  2. Otherwise remove the **first (oldest) stored record**.
  Then insert the new record at its row-number/rank position. Consequences:
  - An error displaces the newest warning before it displaces any error.
  - A sink of 16 errors evicts the oldest error (existing FIFO behavior
    unchanged).
  - A sink of 16 warnings drops its newest (16th) warning and appends the new
    one, so the newest 16 warnings are not retained; it retains warnings
    1-15 and the newest.
  - A full sink with warnings and errors never loses an error to a warning.
- **Return code.** `push`, `push_record`, and `push_reply` set
  `last_return_code = SQL_SUCCESS_WITH_INFO` unless it is already `SQL_ERROR`
  (an existing `SQL_ERROR` is never overwritten with SWI). `set_reply` records
  its `return_code` argument; `set` records `SQL_ERROR`; `set_warning` records
  `SQL_SUCCESS_WITH_INFO`.
- **`SQLExtendedFetch` row group.** In `write_row`
  (`sdk/src/odbc/ffi/statement/fetch.rs`): keep collecting the row's records in
  a scratch sink. When `extended` is true and the row outcome is
  `BoundRow::Row(_)` with records:
  - push the row's `Error`-severity records first (in their collected order,
    with their original state/message/native);
  - push `01S01` "Error in row" with `Severity::Warning` (when the row had at
    least one record);
  - push the row's `Warning`-severity records (in their collected order).
  Every per-row record (including `01S01`) carries the 1-based rowset element
  in `row_number` (`row_index + 1`), so the statement sink's row-number order
  keeps each row's group together (`[row 1 error, 01S01, row 1 warnings]`,
  then row 2, and so on). A failed row's error record precedes `01S01` (the
  row's first record is the highest rank), while a warning-only row still opens
  its group with `01S01` followed by its warning detail. The 3.x
  `SQLFetch`/`SQLFetchScroll` path writes directly to the statement sink with
  the same per-row `row_number`; row-number-first insertion keeps each row's
  error records before its warnings and never returns `01S01`. A whole-function
  error (not `BoundRow::Row(_)`) still posts no `01S01` and keeps row number -1.
- **Row-number ordering and the fetch cap (resolved 2026-12-23).** The
  reference's cross-row ordering and a fetch-scoped record cap are implemented
  by task `per-row-diagnostic-ordering-beyond-01s01`:
  `DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` is **resolved** in
  `docs/archive/deferred/archive/2026-12.md` and removed from `docs/archive/deferred/open.md`.
  Fetch per-row records carry the 1-based rowset element in
  `SQL_DIAG_ROW_NUMBER` (including `01S01`; `SQL_DIAG_COLUMN_NUMBER` stays -1,
  deferred), and the fetch path raises its sink cap after the last diagnostics
  clear to `min(rowset_size * (2 * bound_columns + 2), MAX_FETCH_RECORDS)`
  clamped to at least 16, with `bound_columns = bindings.len() +
  bookmark_binding.is_some()` and `MAX_FETCH_RECORDS = 1_024` (fixed; per-row
  status stays in the row status array); `clear()` resets the cap to 16. The
  extended-fetch per-row scratch sink holds
  at least `2 * bound_columns + 1` records. The within-row rank rule, the
  status array, and the eviction rule are unchanged.
  `extended_fetch_all_rows_error` stays a documented `PENDING_REPLAY` capture
  deviation (SQLSRV32 returns `01S01` first per failed row; flex returns
  `[22002, 01S01]` per row).

### 3. D5 — SQLSTATE classes

- **Connect auth failure is `08001`.** In `sdk/src/odbc/connect.rs` the four
  `error.is_auth_failure()` sites change from `SqlState::CommunicationLinkFailure`
  (`08S01`) to `SqlState::UnableToConnect` (`08001`):
  `alloc_connect_with_deadline`, `connect`, `auth_config`, and `send_connect`.
  At the last two sites the auth-failure branch becomes the same value as the
  other branch, so simplify to `SqlState::UnableToConnect` (retaining a comment
  that an auth rejection during connect is `08001`, not `08S01`). `is_auth_failure()`
  is a sidecar credential rejection inside a connect function; Appendix A lists
  `08001` for the three connect functions and `28000` is for a data-source
  authorization rejection, not a transport rejection.
- **`InfoError::NoEnvironment` is `08S01`.** In
  `sdk/src/odbc/ffi/connection.rs` the `Err(InfoError::NoEnvironment)` mapping
  changes from `SqlState::UnableToConnect` to
  `SqlState::CommunicationLinkFailure` (`08S01`), keeping the message "The
  environment is not available". The SQLGetInfo page has an `08S01` row and no
  `08001` row. Update the `InfoError::NoEnvironment` doc comment in
  `sdk/src/odbc/info.rs` to `08S01`. The variant currently has no construction
  site; the mapping is defensive and is tested through a small extracted helper
  (or direct unit test of the mapping).
- **`set_env_attr` stays `08S01`.** `sdk/src/odbc/ffi/env.rs` `set_env_attr`
  maps a sidecar auth rejection to `SqlState::CommunicationLinkFailure`
  (`08S01`). `SQLSetEnvAttr` is **not** one of the three connect functions, so
  Appendix A does not allow `08001` there and does list `08S01` for
  `SQLSetEnvAttr`. Leave the code unchanged; pin it with a test.
- **`cancel.rs` stays `08001`.** `CancelOutcome::Transport` and its fallback
  post `08001` by design (ADR 0002; `10-cancel-completeness` pins it). Do not
  change `sdk/src/odbc/ffi/cancel.rs`.
- **`auth.rs` `STATE_TRANSPORT` stays `08S01`.** OAuth-flow transport failures
  during connect already use `08S01`, which Appendix A allows for the connect
  functions; not part of this change.
- Update the `IpcError::is_auth_failure` doc comment in `sdk/src/error.rs` to
  say connect functions report an auth rejection as `08001` and the remaining
  established-handle caller (`SQLSetEnvAttr`) reports `08S01`.
- Existing tests that assert the old value change: in
  `sdk/src/odbc/ffi/env.rs`, `mid_session_authentication_rejection_reports_08s01`
  becomes `mid_session_authentication_rejection_reports_08001` asserting
  `08001` (it drives `SQLConnect`, a connect function);
  `rejected_first_call_leaves_a_host_only_env_with_08001` and the other `08S01`
  assertions on established-handle paths are unchanged. Any `connect.rs` test
  asserting the auth-failure mapping moves to `08001`.

### 4. D6 — message prefix and whole-character ANSI diagnostic text

- **Origin tracking.** `DiagRecord` gains

  ```rust
  #[derive(Clone, Copy, Debug, PartialEq, Eq)]
  pub enum DiagOrigin { Host, Sidecar }
  ```

  with `pub origin: DiagOrigin` on `DiagRecord`. `DiagRecord::new` produces
  `Host`; `DiagRecord::from_reply` produces `Sidecar`. `set_reply` and
  `push_reply` set `origin = Sidecar` on the fallback record and on every
  record built from the reply's `diagnostics` list. Host paths that build a
  record from a sidecar reply's state/message by hand set
  `record.origin = DiagOrigin::Sidecar` (notably the per-row records in
  `sdk/src/odbc/ffi/statement/array.rs` and the `auth_config` fallback); every
  host validation, sequence, local conversion, configuration, and transport
  record is `Host`. There is no protocol change: the wire `Diagnostic` has no
  origin field, and every record derived from a reply is sidecar-origin by
  construction.
- **Prefix (composed at read time, not stored).** The prefix is not stored in
  `DiagRecord.message`; the stored message stays unprefixed and bounded to
  4 KiB. The diagnostic read paths compose the returned text:
  - `DiagOrigin::Host` → `"[Flex Connect][flex-odbc]" + message`.
  - `DiagOrigin::Sidecar` → `"[Flex Connect][flex-odbc][" + dbms_name + "]" + message`
    when the owning connection has a cached, non-empty `SQL_DBMS_NAME`
    (`Connection::cached_dbms_name()`); otherwise
    `"[Flex Connect][flex-odbc]" + message` (the two-element form).
  - `dbms_name` is used verbatim (no escaping or trimming beyond the non-empty
    test); an empty cached name behaves as not cached.
  - The prefix is resolved from the handle that owns the sink: a DBC uses its
    own `cached_dbms_name()`; a STMT uses its connection's; a DESC uses its
    parent connection's (or its parent statement's connection); an ENV has no
    connection and always uses the two-element `[Flex Connect][flex-odbc]`.
  - Because the prefix is composed at read time, caching `SQL_DBMS_NAME` with
    a successful `SQLGetInfo(SQL_DBMS_NAME)` after a record was posted changes
    the prefix of that already-stored record on the next read; a disconnect
    clears the cache and the two-element form returns.
- **Where the prefix applies.** Only the diagnostic message text: the
  `MessageText` of `SQLGetDiagRec`/`SQLGetDiagRecW` and
  `SQLGetDiagField(SQL_DIAG_MESSAGE_TEXT)`/`SQLGetDiagFieldW(SQL_DIAG_MESSAGE_TEXT)`.
  `SQL_DIAG_SQLSTATE`, `SQL_DIAG_CLASS_ORIGIN`, `SQL_DIAG_SUBCLASS_ORIGIN`,
  `SQL_DIAG_CONNECTION_NAME`, `SQL_DIAG_SERVER_NAME`, and
  `SQL_DIAG_DYNAMIC_FUNCTION` are not prefixed.
- **Whole-character ANSI writer.** Add a `SQLSMALLINT` variant in
  `sdk/src/odbc/ffi/strings.rs` (for example
  `write_output_string_whole_chars_short(destination: *mut SQLCHAR, buffer_length: SQLSMALLINT, source: &str, length_pointer: *mut SQLSMALLINT) -> SQLRETURN`)
  that mirrors `write_output_string_whole_chars` with the diagnostic
  `SQLSMALLINT` length pair and the existing `write_bytes` outcome rules:
  - negative `buffer_length` → `SQL_ERROR`, nothing written;
  - `TextLengthPtr` gets the full encoded byte length of the composed text
    capped at `SQLSMALLINT::MAX` (32767), before any truncation decision,
    including when the destination is null or `buffer_length` is 0;
  - null destination or `buffer_length == 0` → `SQL_SUCCESS`, nothing
    written;
  - otherwise copy the longest prefix of whole characters (iterating the Rust
    `char`s of the source and encoding each with `encode_ansi`) whose encoded
    bytes fit in `buffer_length - 1`, terminate with NUL, and return
    `SQL_SUCCESS` when all of the encoded text fit, `SQL_SUCCESS_WITH_INFO`
    when truncated.
  A character encoded to two (or more) bytes in the active code page is never
  split, so the copied bytes never end in a dangling lead byte. Use this
  writer for `SQLGetDiagRec` and `SQLGetDiagField(SQL_DIAG_MESSAGE_TEXT)` in
  `sdk/src/odbc/ffi/diagnostics.rs` instead of `encode_ansi` + `write_bytes`.
  The wide paths already write whole `SQLWCHAR` units
  (`write_wide_output_string` / `write_wide_output_string_bytes`); they take
  the composed prefixed text and keep their existing length/truncation rules
  (`SQLGetDiagRecW` counts units; `SQLGetDiagFieldW` counts bytes and requires
  an even `BufferLength`).
- **No other caller changes.** `write_bytes` and the systemic DBCS split in
  other callers (B2) are not changed.
- **Existing tests.** Unit tests that read `DiagRecord.message` directly see
  the unprefixed stored text and stay valid. Tests that read through
  `SQLGetDiagRec`/`W` or `SQLGetDiagField`/`W` and assert exact message text or
  `StringLengthPtr` must expect the composed prefixed text/length (the prefix
  is 25 bytes: `[Flex Connect][flex-odbc]`; a DBMS name adds `[<name>]`, i.e.
  `2 + len(utf8)` bytes). Representative sites:
  `sdk/src/odbc/ffi/diagnostics.rs` (`get_diag_rec_reads_config_failure`,
  `get_diag_recw_reads_config_failure`, and the message assertions at the
  `MESSAGE_TEXT` reads), `sdk/abi-tests/tests/diagnostics.rs` (all
  `SQL_DIAG_MESSAGE_TEXT` and `SQLGetDiagRec` text assertions, including
  `get_diag_field_record_fields_through_the_dll` and
  `failed_driver_connect_w_answers_the_dm_copy_sequence`), and
  `sdk/src/odbc/ffi/connection.rs` (sidecar message tests). Keep the message
  assertions exact with the two-element prefix where no `SQL_DBMS_NAME` was
  cached.

### 5. B1 — already satisfied by #817; verify only

Verified in the current tree (commit `39760752` #817; deferred entry
`DEF-2026-12-17-b1-residual-the-statement-text-cap-and-i` resolved 2026-12-19):

- `sdk/src/odbc/statement_text.rs`: `STATEMENT_HEADROOM = 64 * 1024`,
  `MAX_STATEMENT_BYTES = MAX_MESSAGE_SIZE - STATEMENT_HEADROOM = 67_043_328`,
  `MAX_STATEMENT_UNITS = MAX_STATEMENT_BYTES / 2 = 33_521_664`.
- `sdk/src/odbc/info.rs`: `SQL_MAX_STATEMENT_LEN` (105) returns
  `InfoValue::Integer(MAX_STATEMENT_UNITS as u32)` = 33,521,664, host-owned and
  not advertisable; callers `/ unit test` expect `33_521_664`.
- `sdk/src/odbc/ffi/statement/exec.rs`: `SQLExecDirect`/`SQLExecDirectW` and
  `SQLPrepare`/`SQLPrepareW` use `read_statement_bytes`/`read_statement_wide_units`
  with the statement caps; an over-cap input is `DriverError::StringTooLong`
  mapped to `SQL_ERROR`/`HY000` before any request. Other input strings keep
  the 1 MiB / 524,288-unit caps and `HY090`.
- ABI tests `sdk/abi-tests/tests/statement_execution.rs` already assert the
  over-cap `HY000` for `SQLExecDirect`/`SQLPrepare`; `sdk/src/odbc/ffi/strings.rs`
  asserts the two constants; `test-harness/tests/connection_get_info.rs`
  expects 33,521,664.

No code change for B1. The spec records it as verified; the coder only updates
the C4-14 status/tests note if the archived/deferred text still says pending.

## Host behavior contract

1. `DiagSink` accepts only five-byte `[0-9A-Z]` SQLSTATEs whose class matches
   the record's severity (`01` for warning; not `01`/`00` for error); otherwise
   it substitutes `01000`/`HY000` and appends the rejected raw value to the
   message as `(raw SQLSTATE: <excerpt>)` (or `raw SQLSTATE: <excerpt>` for an
   empty message), then applies the existing control-character strip and 4 KiB
   bound.
2. Records in a sink are ordered by rank (error, class 02, warning), stable
   within a rank. The sink holds at most 16 records; a full sink evicts its
   newest warning before any error, and evicts its oldest record when no
   warning exists. Appending a record never overwrites an existing `SQL_ERROR`
   return code with `SQL_SUCCESS_WITH_INFO`.
3. `SQLExtendedFetch` row groups put a failed row's error record before
   `01S01`; a warning-only row starts with `01S01`; warnings follow.
4. A connect-function auth rejection (`is_auth_failure()`) is `08001`;
   `InfoError::NoEnvironment` is `08S01`; `SQLSetEnvAttr`'s env-handshake auth
   rejection stays `08S01`; cancel transport stays `08001`.
5. Diagnostic message text is composed at read time as
   `[Flex Connect][flex-odbc]<message>` (host origin or no cached
   `SQL_DBMS_NAME`) or `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]<message>`
   (sidecar origin with a cached, non-empty name). ANSI truncation copies
   whole encoded characters; `TextLengthPtr` is the full composed byte count
   capped at 32767; null destination and `BufferLength` 0 write nothing and
   return `SQL_SUCCESS`; negative `BufferLength` is `SQL_ERROR`; truncation is
   `SQL_SUCCESS_WITH_INFO` with no diagnostic record.
6. `SQL_MAX_STATEMENT_LEN` reports 33,521,664 and over-cap statement text is
   `HY000` (already landed).

## Scenarios

No `ScenarioDefinition` is added: diagnostics are host-local, no SQL Server
capture exists for these rules, and CI has no SQL Server. Each row is a host
test scenario, classified for replay.

| Scenario | What it proves | Replay / portability | Test |
|---|---|---|---|
| `sanitize_state_accepts_reference_syntax` | Five `[0-9A-Z]` bytes with the class matching severity are kept unchanged: `HY000`, `42S02`, `22003`, `08S01`, `IM002` for errors; `01000`, `01004`, `01S01`, `01S07` for warnings; message unchanged. | none / portable | Unit `sanitize_state_accepts_and_rejects_by_class`; ABI `diag_rec_sanitizes_invalid_sidecar_sqlstates` |
| `sanitize_state_error_rejects_warning_and_success_classes` | An error record with raw `01004`, `01000`, `00000`, `hy000`, `HY00`, `HY0000`, `HY 00`, empty, or non-ASCII is replaced by `HY000`. | none / portable | Unit `sanitize_state_maps_invalid_states_per_severity` |
| `sanitize_state_warning_requires_class_01` | A warning record with raw `42S02`, `HY000`, `0100`, `010045`, `0100a`, or empty is replaced by `01000`; a valid `01xxx` is kept. | none / portable | Unit `sanitize_state_maps_invalid_states_per_severity` |
| `sanitize_state_keeps_the_raw_state_in_the_message` | A rejected raw value is appended as ` (raw SQLSTATE: <excerpt>)` (empty message: `raw SQLSTATE: <excerpt>`), excerpt cut at 32 bytes on a char boundary, control characters stripped, result still bounded to 4 KiB; accepted raw states leave the message untouched. | none / portable | Unit `sanitize_state_appends_the_raw_state_to_the_message` |
| `sanitize_state_applies_on_every_sink_entry` | `set`, `set_warning`, `push`, `push_record`, `set_reply`, `push_reply`, and `set_records` all sanitize; a reply fallback uses `01000` for SWI and `HY000` for error, reply list records by raw class (`01` warning, else error). | none / portable | Unit `sanitize_applies_on_every_sink_entry` |
| `diag_rec_returns_five_valid_bytes_ansi_and_w` | After an invalid sidecar state (`"bad"`, then `"01004"` on an error), `SQLGetDiagRec` returns SQLSTATE `HY000` (all five bytes + NUL) and `SQLGetDiagRecW` widens the same five bytes; native is kept; message has the prefix and the raw value. | none / portable | Unit `get_diag_rec_returns_all_five_state_bytes`; ABI `diag_rec_sanitizes_invalid_sidecar_sqlstates` |
| `diag_push_orders_errors_before_warnings` | Same row (or unset): pushing a warning then an error yields `[error, warning]`; pushing two errors and a warning keeps error insertion order and places the warning last. | none / portable | Unit `push_inserts_errors_before_warnings` |
| `diag_push_orders_class_02_between_error_and_warning` | Same row: pushing `01004`, `02000`, `22003` yields `[22003, 02000, 01004]` (rank 0, 1, 2), stable within each rank. | none / portable | Unit `push_orders_class_02_between_error_and_warning` |
| `diag_orders_records_by_row_number_first` | Cross-row ordering: `SQL_ROW_NUMBER_UNKNOWN` (-2) first, then no-row (`SQL_NO_ROW_NUMBER` -1/unset 0), then specific rows ascending; within a row rank and insertion order are stable. | none / portable | Unit `sdk/src/odbc/diag.rs` (`insert_orders_by_row_number_then_rank`) |
| `diag_sink_cap_configurable_and_clear_resets` | Default cap is 16; a raised cap retains up to that cap; `clear()` resets the cap to 16. | none / portable | Unit `sdk/src/odbc/diag.rs` (`record_cap_is_configurable_and_clear_resets_it`) |
| `diag_sink_raised_cap_eviction_unchanged` | At a raised cap, a new error evicts the newest warning first and all-error sinks evict the oldest (FIFO). | none / portable | Unit `sdk/src/odbc/diag.rs` (`raised_cap_evicts_newest_warning_before_errors`) |
| `fetch_record_cap_formula_and_ceiling` | Fetch cap is `min(rowset_size * (2 * bound_columns + 2), MAX_FETCH_RECORDS)` clamped to at least 16; `MAX_FETCH_RECORDS = 1_024`. | none / portable | Unit `fetch_record_cap_clamps_to_16_and_1024` |
| `extended_fetch_large_rowset_groups_retained` | `SQLExtendedFetch` rowset 20 over `many_rows` with `SQL_C_TYPE_DATE` (`07006` per row) retains all 40 records: per row `[07006, 01S01]`, row numbers 1..20, all statuses `SQL_ROW_ERROR`. | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` |
| `extended_fetch_second_rowset_restarts_row_numbers` | A second `SQLExtendedFetch` rowset reports row numbers 1..20 again (rowset element, not absolute row). | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` |
| `fetch_scroll_large_rowset_retains_row_error_records` | `SQLFetchScroll` rowset 20 over `many_rows` with `SQL_C_TYPE_DATE` returns `SQL_ERROR`, all statuses `SQL_ROW_ERROR`, 20 `07006` records with row numbers 1..20 and no `01S01`. | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` |
| `fetch_scroll_large_rowset_mixed_outcomes` | `SQLFetchScroll` rowset 20 over `many_rows` with `SQL_C_CHAR` BufferLength 2: rows 1-9 succeed, rows 10-20 are `22003`; returns `SQL_SUCCESS_WITH_INFO` with 11 records at row numbers 10..20. | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` |
| `diag_fetch_scroll_row_numbers_through_the_dll` | ABI: rowset 20 `SQLFetchScroll` over `many_rows` with `SQL_C_TYPE_DATE`: `SQL_DIAG_NUMBER` 20, `SQLGetDiagRec` loop 1..=20 (`07006`, then `SQL_NO_DATA`), `SQL_DIAG_ROW_NUMBER` 1..20, status array 20 × `SQL_ROW_ERROR`. | none / portable | ABI `sdk/abi-tests/tests/diagnostics.rs` |
| `diag_extended_fetch_row_numbers_through_the_dll` | ABI: rowset 20 `SQLExtendedFetch`: `SQL_DIAG_NUMBER` 40, 40 records alternating `07006`/`01S01` with row numbers 1,1..20,20, status array 20 × `SQL_ROW_ERROR`. | none / portable | ABI `sdk/abi-tests/tests/diagnostics.rs` |
| `parameter_array_no_row_warning_precedes_row_error` | Existing `FAIL_CONTINUE` parameter-array test reflects row-number ordering: the no-row top-level warning precedes the row-2 error. | none / portable | SDK conformance `test-harness/tests/statement_parameter_arrays.rs` (`parameter_array_continue_after_error_reports_success_with_info`, updated) |
| `diag_sink_full_evicts_newest_warning_before_errors` | With 16 records including warnings and errors, a new error evicts the newest warning, not the oldest record and not an error; filling a 16-record mix with errors ends with all errors. | none / portable | Unit `full_sink_evicts_the_newest_warning_before_errors` |
| `diag_sink_full_all_errors_evicts_oldest` | 21 error pushes keep messages 5-20 (existing FIFO behavior). | none / portable | Unit `sink_is_bounded` (unchanged) |
| `diag_sink_full_all_warnings_rolls_the_newest` | 18 warning pushes keep warnings 1-15 plus 18 (warning 16 and 17 are evicted as the newest each time); `set_reply` with 18 class-01 diagnostics yields record 1 first and record 18 last. | none / portable | Unit `full_sink_of_warnings_keeps_the_latest_records`; updated `set_reply_uses_the_diagnostics_in_order_and_caps_them` |
| `diag_push_keeps_existing_sql_error_return_code` | `push`, `push_record`, and `push_reply` after `set`/`set_reply(SQL_ERROR)` leave `last_return_code == SQL_ERROR`; they set SWI from `SQL_SUCCESS`. | none / portable | Unit `push_does_not_downgrade_an_error` (extended) |
| `extended_fetch_row_error_record_precedes_01s01` | An `SQLExtendedFetch` row with a bound-row error (e.g. NULL data with no indicator → `22002`) records `22002` first and `01S01` after it; two failed rows are now grouped by row number (`[22002, 01S01, 22002, 01S01]`, row numbers 1,1,2,2). | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (`extended_fetch_row_error_record_precedes_01s01`, updated) |
| `extended_fetch_warning_group_starts_with_01s01` | A warning-only row (e.g. `01004` on row 1) records `01S01` first, then `01004`, both with row number 1. | none / portable | SDK conformance `test-harness/tests/statement_extended_fetch.rs` (`extended_fetch_warning_group_starts_with_01s01`) |
| `diag_sink_cap_stays_16` | The default (non-fetch) cap is `MAX_RECORDS = 16`; 17 insertions leave 16 records, and `parameter_array_diagnostics_cap_at_sixteen_records` keeps its 16-record result. | none / portable | Unit `sink_is_bounded`; SDK conformance `parameter_array_diagnostics_cap_at_sixteen_records` |
| `connect_auth_failure_reports_08001` | A sidecar `Unauthenticated` rejection on `SQLConnect` (and the shared connect helpers `alloc_connect_with_deadline`, `connect`, `auth_config`, `send_connect`) posts `08001`, not `08S01` or `28000`; returns `SQL_ERROR`. | none / portable | Unit `connect_auth_failure_reports_08001`; updated `mid_session_authentication_rejection_reports_08001` |
| `sql_get_info_no_environment_reports_08s01` | Mapping `InfoError::NoEnvironment` in `SQLGetInfo` posts `08S01` `"The environment is not available"` (message prefixed at read time), returns `SQL_ERROR`. | none / portable | Unit `sql_get_info_no_environment_reports_08s01` |
| `set_env_attr_auth_failure_stays_08s01` | A sidecar auth rejection on `SQLSetEnvAttr` stays `08S01` (not a connect function per Appendix A). | none / portable | Unit `set_env_attr_auth_failure_stays_08s01` |
| `cancel_transport_stays_08001` | Cancel transport failure and fallback stay `08001` (ADR 0002). | none / portable | Existing cancel unit tests (unchanged) |
| `diag_message_host_prefix` | Host-origin records on ENV/DBC/STMT/DESC read as `[Flex Connect][flex-odbc]` + stored message (25-byte prefix), ANSI and W. | none / portable | Unit `message_prefix_is_host_or_sidecar_with_cached_dbms_name`; ABI `diag_message_prefix_through_the_dll` |
| `diag_message_sidecar_prefix_with_dbms_name` | Sidecar-origin records read as `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` + message once `SQLGetInfo(SQL_DBMS_NAME)` has been cached; the DBMS name is verbatim. | none / portable | Unit `message_prefix_is_host_or_sidecar_with_cached_dbms_name`; ABI `diag_message_prefix_through_the_dll` |
| `diag_message_sidecar_prefix_without_dbms_name` | Before `SQLGetInfo(SQL_DBMS_NAME)` succeeds (and when the cached name is empty, or on an ENV handle), sidecar-origin records use the two-element `[Flex Connect][flex-odbc]` prefix. | none / portable | Unit `message_prefix_falls_back_to_two_elements_without_dbms_name`; ABI `diag_message_prefix_through_the_dll` |
| `diag_message_prefix_tracks_later_cached_dbms_name` | A record posted before the cache is populated returns the two-element form, then `[<name>]` after a later successful `SQLGetInfo(SQL_DBMS_NAME)`; disconnect clears the cache and returns the two-element form. | none / portable | Unit `message_prefix_uses_the_current_dbms_name_after_caching` |
| `diag_message_prefix_on_all_handle_types` | Prefix applies to `SQLGetDiagRec`/`W` MessageText and `SQLGetDiagField`/`W` id 6 on ENV, DBC, STMT, and DESC; `SQL_DIAG_SQLSTATE`/origin/name fields are unprefixed. | none / portable | Unit `message_prefix_applies_to_get_diag_field_message_text`; ABI `diag_message_prefix_through_the_dll` |
| `diag_message_ansi_truncation_keeps_whole_characters` | The new `SQLSMALLINT` whole-character writer copies a prefix whose active-codepage encoding fits `BufferLength - 1` without splitting a multibyte character; returns SWI; reports full composed byte length; null destination / `BufferLength` 0 → `SQL_SUCCESS`; negative → `SQL_ERROR`; no diagnostic record. | none / portable | Unit `diagnostic_text_writer_keeps_whole_characters`; ABI `get_diag_rec_message_truncation_keeps_whole_characters` |
| `diag_message_wide_form_carries_prefix` | `SQLGetDiagRecW` reports composed units and `SQLGetDiagFieldW` composed byte length (even BufferLength); both include the prefix; truncation pair-safe per existing rules. | none / portable | Unit `message_prefix_applies_to_get_diag_field_message_text`; ABI `diag_message_prefix_through_the_dll` |
| `b1_sql_max_statement_len_and_cap_verified` | `SQL_MAX_STATEMENT_LEN` returns 33,521,664; over-cap statement text is `HY000` before the round trip; other strings keep `HY090` caps. Already green from #817. | none / portable | Existing `sdk/abi-tests/tests/statement_execution.rs`, `sdk/src/odbc/ffi/strings.rs`, `test-harness/tests/connection_get_info.rs` |

The mechanical replay rules in the skill apply to `ScenarioDefinition`s only, so
these rows carry no `flex`/`capture-only` value. The golden `PENDING_REPLAY`
table and the pinned flex/portable set do not change.

## Expected outcomes

"SQLSTATE" is the state read by `SQLGetDiagRec`/`SQLGetDiagField`; the diag
read entrypoints post no record for their own outcomes. "Output" is the
returned buffer; ANSI lengths are bytes, `SQLGetDiagRecW` lengths are units,
`SQLGetDiagFieldW` lengths are bytes. `HOST = "[Flex Connect][flex-odbc]"` (25
bytes); `SIDE(n) = HOST + "[" + n + "]"`.

| Call | Condition | Return | SQLSTATE | Output |
|---|---|---|---|---|
| `push(Error, raw, ...)` | raw `HY000`, `42S02`, `22003`, `08S01`, `IM002` | n/a | kept | message unchanged |
| `push(Warning, raw, ...)` | raw `01000`, `01004`, `01S01`, `01S07` | n/a | kept | message unchanged |
| `push(Error, "01004", 7, "msg")` | warning-class state on an error record | n/a | `HY000` | message `"msg (raw SQLSTATE: 01004)"`; native 7 |
| `push(Error, "00000", 0, "msg")` | success-class state on an error record | n/a | `HY000` | message `"msg (raw SQLSTATE: 00000)"` |
| `push(Error, "hy000", 0, "msg")` | lowercase is not `[0-9A-Z]` | n/a | `HY000` | message `"msg (raw SQLSTATE: hy000)"` |
| `push(Error, "HY", 0, "")` | short raw on an error record | n/a | `HY000` | message `"raw SQLSTATE: HY"` |
| `push(Warning, "42S02", 0, "msg")` | error-class state on a warning record | n/a | `01000` | message `"msg (raw SQLSTATE: 42S02)"` |
| `push(*, "bad\u{1}x", 0, "m")` | control chars stripped after suffix append | n/a | fallback | message `"m (raw SQLSTATE: badx)"` |
| `push(Error, long_raw, 0, "m")` | raw excerpt 64 bytes | n/a | fallback | excerpt is the first 32 bytes; whole message ≤ 4 KiB |
| `set_reply(&[d1(01004), d2(22003)], fallback, SQL_ERROR)` | mixed reply list | n/a | d1 `01004`, d2 `22003` | order `[22003, 01004]`; return code `SQL_ERROR` |
| `set_reply(&[], bad_fallback, SQL_ERROR)` | empty list, fallback raw `42S02` | n/a | `42S02` | fallback record; origin Sidecar |
| `set_reply(&[], "01004", SQL_SUCCESS_WITH_INFO)` | warning fallback with error-class raw | n/a | `01000` | raw suffix; return code SWI |
| `push(Error, "22003")` then `push(Warning, "01004")` | ordering (same/unset row) | n/a | — | records `[22003, 01004]` |
| `push` records with rows `2` (`22003`), unset (`01004`), `1` (`22002`), `-2` (`01004`), `2` (`01004`), `1` (`02000`) | row-number-first ordering | n/a | — | records `[01004@-2, 01004@no-row, 22002@1, 02000@1, 22003@2, 01004@2]` |
| Fetch cap, rowset 20 with 1 bound column | cap formula | n/a | — | cap 80; `clear()` resets to 16; `MAX_FETCH_RECORDS` 1_024 |
| `SQLFetchScroll` rowset 20, `many_rows`, column `SQL_C_TYPE_DATE` | per-row errors beyond 16 | `SQL_ERROR` | `07006` first | statuses 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 20; records `07006@1`..`07006@20`, column -1 |
| `SQLExtendedFetch` rowset 20, `many_rows`, column `SQL_C_TYPE_DATE` | per-row groups beyond 16 | `SQL_SUCCESS_WITH_INFO` | `07006` first | statuses 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40; `[07006@i, 01S01@i]` for i = 1..20 |
| `SQLExtendedFetch` second rowset (rows 21-40) | rowset-element numbering | `SQL_SUCCESS_WITH_INFO` | `07006` first | row numbers 1..20 again |
| `SQLFetchScroll` rowset 20, `many_rows`, `SQL_C_CHAR` BufferLength 2 | mixed outcomes | `SQL_SUCCESS_WITH_INFO` | `22003` first | statuses 9 × `SQL_ROW_SUCCESS` then 11 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 11; records `22003@10`..`22003@20` |
| `push(Warning, "01004")`, `push(Error, "02000")`, `push(Error, "22003")` | class 02 between | n/a | — | records `[22003, 02000, 01004]` |
| 16 records incl. warnings, then `push(Error, "22003")` | eviction | n/a | — | newest warning removed; error appended at its rank; length 16 |
| 16 errors, then `push(Error, ...)` | eviction | n/a | — | oldest removed; FIFO |
| 16 warnings, then `push(Warning, ...)` | eviction | n/a | — | record 16 removed, new warning appended; first stays record 1 |
| 18 class-01 diagnostics via `set_reply` | cap | n/a | — | records 1-15 then 18 (length 16) |
| `set("HY000")`, then `push(Warning, "01000")` | precedence | n/a | `HY000` | `last_return_code` stays `SQL_ERROR`; 2 records |
| `SQLExtendedFetch` row with `22002` error | extended row group | `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` per existing | `22002` | records `[22002@row, 01S01@row]` |
| `SQLExtendedFetch` row with `01004` warning | extended row group | `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO` per existing | `01S01` | records `[01S01@row, 01004@row]` |
| `SQLExtendedFetch` two failed rows (`22002`) | cross-row grouping | `SQL_SUCCESS_WITH_INFO` | `22002` | records `[22002@1, 01S01@1, 22002@2, 01S01@2]` |
| `parameter_array_continue_after_error` (`FAIL_CONTINUE`) | no-row warning before row-2 error | `SQL_SUCCESS_WITH_INFO` | `01000` first | records `[01000@-1 (raw HY000 suffix, col -1), HY000@2 (col 1)]` |
| `parameter_array_diagnostics_cap_at_sixteen_records` | non-fetch cap 16 | `SQL_SUCCESS_WITH_INFO` | `01S02` first | record 1 `01S02@-1`; records 2-15 `(1)`..`(14)` @2; record 16 `(16)` @2 |
| `SQLConnect` | sidecar returns `Unauthenticated` | `SQL_ERROR` | `08001` | not `08S01`, not `28000` |
| `SQLSetEnvAttr` | sidecar returns `Unauthenticated` | `SQL_ERROR` | `08S01` | unchanged |
| `SQLGetInfo` with `InfoError::NoEnvironment` | defensive mapping | `SQL_ERROR` | `08S01` | message `HOST` + `"The environment is not available"` |
| `SQLCancel` transport failure | ADR 0002 | `SQL_ERROR` | `08001` | unchanged |
| `SQLGetDiagRec` | host record `HY024`, message `"Invalid attribute value"` | `SQL_SUCCESS` | `HY024` | message `HOST` + text; `TextLengthPtr` 25 + len |
| `SQLGetDiagRecW` | same record | `SQL_SUCCESS` | `HY024` | UTF-16LE `HOST` + text; `TextLengthPtr` in units |
| `SQLGetDiagRec` | sidecar record `42S02`, message `"ab"`, DBMS name `"MockDB"` cached | `SQL_SUCCESS` | `42S02` | message `"[Flex Connect][flex-odbc][MockDB]ab"`; length 35 |
| `SQLGetDiagRec` | sidecar record, no cached DBMS name | `SQL_SUCCESS` | `42S02` | message `HOST` + `"ab"`; length 27 |
| `SQLGetDiagRec` | sidecar record, cached name `""` | `SQL_SUCCESS` | state | two-element prefix |
| `SQLGetDiagField`/`W` id 6 | host or sidecar record | `SQL_SUCCESS` | state | composed message; `SQLGetDiagFieldW` byte count |
| `SQLGetDiagField` id 4 / 8 / 9 / 10 / 11 | any record | `SQL_SUCCESS` | state | unprefixed values |
| `SQLGetDiagRec` | composed message `"abcé..."`, `BufferLength` cuts a 2-byte character | `SQL_SUCCESS_WITH_INFO` | state | whole-char prefix + NUL; `TextLengthPtr` full composed bytes; no record |
| `SQLGetDiagRec` | null `MessageText`, nonzero `BufferLength` | `SQL_SUCCESS` | state | no write; full composed byte count |
| `SQLGetDiagRec` | `BufferLength` 0 | `SQL_SUCCESS` | state | no write; full composed byte count |
| `SQLGetDiagRec` | `BufferLength` -1 | `SQL_ERROR` | none posted | no write |
| `SQLGetInfo` | `SQL_MAX_STATEMENT_LEN` on both entrypoints | `SQL_SUCCESS` | — | `SQLUINTEGER` 33,521,664 |
| `SQLExecDirect`/`SQLPrepare` | text over `MAX_STATEMENT_BYTES`/`UNITS` | `SQL_ERROR` | `HY000` | before any request (existing) |

## Test plan

### Unit tests in `sdk/src/odbc/diag.rs`

Add/update the existing `mod tests`:

- `sanitize_state_accepts_and_rejects_by_class`: accepted/rejected table for
  both fallbacks, including `"HY000"`, `"42S02"`, `"22003"`, `"08S01"`,
  `"IM002"`, `"01000"`, `"01004"`, `"01S01"`, `"01S07"`, `"00000"`, `"02000"`,
  `"hy000"`, `"HY00"`, `"HY0000"`, `"HY 00"`, `""`, `"HYé00"`.
- `sanitize_state_maps_invalid_states_per_severity`: error fallback
  `HY000`/warning fallback `01000` over the same table; checks the five-byte
  result arrays.
- `sanitize_state_appends_the_raw_state_to_the_message`: suffix format for
  non-empty and empty messages, 32-byte excerpt cut on a char boundary,
  control-char stripping after append, 4 KiB bound after append, and no suffix
  when accepted.
- `sanitize_applies_on_every_sink_entry`: `set`, `set_warning`, `push`,
  `push_record`, `set_reply` (fallback and mixed list), `push_reply`,
  `set_records`.
- `push_inserts_errors_before_warnings`,
  `push_orders_class_02_between_error_and_warning`.
- `full_sink_evicts_the_newest_warning_before_errors`,
  `full_sink_of_warnings_keeps_the_latest_records`; keep `sink_is_bounded`
  (all-error FIFO unchanged); update
  `set_reply_uses_the_diagnostics_in_order_and_caps_them` to expect record 1
  first and record 18 last (records 16 and 17 evicted as newest warnings), and
  update every `push` call in the existing tests to pass `Severity::Error` or
  `Severity::Warning`.
- `push_does_not_downgrade_an_error`: extend to assert `push_record` and
  `push_reply` also keep `SQL_ERROR`, and that `push` from `SQL_SUCCESS` sets
  SWI.
- `record_carries_host_or_sidecar_origin`: `DiagRecord::new` is `Host`,
  `from_reply` and the `set_reply`/`push_reply` fallback are `Sidecar`.
- Remove/replace `state_is_padded_and_truncated` (no padding/truncation
  remains); `a_normal_message_is_unchanged` still holds for stored records.

### Unit tests in `sdk/src/odbc/ffi/strings.rs`

- `diagnostic_text_writer_keeps_whole_characters`: new SQLSMALLINT
  whole-character writer: full text fit, truncation to `BufferLength - 1`
  bytes at a whole character, SWI on truncation, full encoded length in
  `TextLengthPtr` (capped at 32767), null destination → SUCCESS with length,
  `BufferLength` 0 → SUCCESS with length, negative → ERROR. For a multibyte
  active-codepage character, construct the expected cut from `encode_ansi` of
  the prefix so the test is meaningful on any code page (and skips the
  mid-character assertion when the active code page encodes every test char to
  one byte).

### Unit tests in `sdk/src/odbc/ffi/diagnostics.rs`

- `get_diag_rec_returns_all_five_state_bytes`: set an ENV/DBC record with raw
  `"bad"` and with `"01004"` on an error, read through `SQLGetDiagRec` and
  `SQLGetDiagRecW`: state is `HY000`, then the five bytes + NUL / six units,
  native preserved, message carries the prefix and the raw value.
- `message_prefix_is_host_or_sidecar_with_cached_dbms_name`: host record →
  `HOST` + message; sidecar record with a DBC cached name `"MockDB"` →
  `HOST + "[MockDB]"` + message through both ANSI and W; DBMS name containing
  spaces/brackets is verbatim.
- `message_prefix_falls_back_to_two_elements_without_dbms_name`: sidecar
  record before caching, with an empty cached name, and on an ENV handle;
  DESC and STMT inherit the connection's cached name.
- `message_prefix_uses_the_current_dbms_name_after_caching`: post a record,
  read the two-element form, call `cache_dbms_name("MockDB")` (or
  `SQLGetInfo(SQL_DBMS_NAME)` with the mock), read `[MockDB]`; clear the cache
  (disconnect path) and read the two-element form again.
- `message_prefix_applies_to_get_diag_field_message_text`: `SQLGetDiagField`
  and `SQLGetDiagFieldW` id 6 carry the prefix and composed byte length;
  `SQL_DIAG_SQLSTATE` (4), `CLASS_ORIGIN` (8), `SUBCLASS_ORIGIN` (9),
  `CONNECTION_NAME` (10), `SERVER_NAME` (11), and `DYNAMIC_FUNCTION` (7) do
  not.
- Update `get_diag_rec_reads_config_failure`,
  `get_diag_recw_reads_config_failure`, and the existing `MESSAGE_TEXT`
  assertions to the `HOST`-prefixed text and lengths.

### Unit tests in `sdk/src/odbc/connect.rs`, `ffi/connection.rs`, `ffi/env.rs`, `ffi/statement/fetch.rs`, `ffi/statement/array.rs`

- `connect_auth_failure_reports_08001` (`connect.rs`): drive each of the four
  mapped paths (`alloc_connect_with_deadline`, `connect`, `auth_config`,
  `send_connect`) with a test server returning `IpcError::Unauthenticated` (or
  a shared helper): `SQL_ERROR` with `08001`; a server failure stays `HY000`.
  Update the env test
  `mid_session_authentication_rejection_reports_08s01` to
  `mid_session_authentication_rejection_reports_08001` (`08001`).
- `sql_get_info_no_environment_reports_08s01` (`ffi/connection.rs`): extract
  the `InfoError` mapping into a helper if needed and assert
  `NoEnvironment` → `SQL_ERROR` / `08S01` / message
  `"The environment is not available"` (stored unprefixed; read prefixed).
- `set_env_attr_auth_failure_stays_08s01` (`ffi/env.rs`): `SQLSetEnvAttr`
  against a server rejecting with `Unauthenticated` keeps `08S01`.
- `extended_fetch_row_error_record_precedes_01s01` and
  `extended_fetch_warning_group_starts_with_01s01`
  (`ffi/statement/fetch.rs` unit or SDK conformance
  `test-harness/tests/statement_extended_fetch.rs`): row-group order on
  `SQLExtendedFetch`; the two-row `22002` test now expects
  `["22002", "01S01", "22002", "01S01"]` with row numbers `[1, 1, 2, 2]` under
  task `per-row-diagnostic-ordering-beyond-01s01`.
- For task `per-row-diagnostic-ordering-beyond-01s01`: add unit tests in
  `diag.rs` for row-number-first ordering, configurable cap/`clear` reset, and
  raised-cap eviction; a fetch-cap formula unit test; SDK conformance tests in
  `test-harness/tests/statement_extended_fetch.rs` for a 20-row rowset over
  `select n from many_rows` with `SQL_C_TYPE_DATE`/`SQL_C_CHAR` bindings and
  second-rowset row numbers; update
  `test-harness/tests/statement_parameter_arrays.rs::parameter_array_continue_after_error_reports_success_with_info`
  (no-row warning first, then row-2 error; `parameter_array_diagnostics_cap_at_sixteen_records`
  is unchanged); and add the two ABI tests in
  `sdk/abi-tests/tests/diagnostics.rs`. The full scenario rows are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- Update `sdk/src/odbc/ffi/statement/array.rs` so per-row records built from
  row replies set `origin = DiagOrigin::Sidecar` and pass the explicit
  severity (`Warning` for class `01`/status SWI, `Error` otherwise); the
  existing array tests keep their stored-message assertions.

### ABI tests in `sdk/abi-tests/tests/diagnostics.rs`

- `diag_rec_sanitizes_invalid_sidecar_sqlstates`: using the mock overrides
  (`MOCK_SIDECAR_SQLSTATE`/`MOCK_SIDECAR_MESSAGE` on a statement execute),
  return `"bad"` and then `"01004"` on an error; read through `SQLGetDiagRec`
  and `SQLGetDiagRecW`: SQLSTATE `HY000`, native/message retained with the raw
  value, host prefix on host records.
- `diag_message_prefix_through_the_dll`: on a connected DBC, a host record
  (e.g. `SQLSetStmtAttr` invalid value `HY024`) reads `HOST` + message; a
  sidecar record reads `HOST` + message before a successful
  `SQLGetInfo(SQL_DBMS_NAME)`, then `HOST + "[<mock dbms name>]"` + message
  after it, on DBC/STMT/DESC and on `SQLGetDiagField`/`W` id 6 and
  `SQLGetDiagRec`/`W`; state/name/origin fields are unprefixed.
- `get_diag_rec_message_truncation_keeps_whole_characters`: request a message
  with a truncated ANSI buffer (e.g. `BufferLength` cutting the prefix) and
  assert `SQL_SUCCESS_WITH_INFO`, a NUL-terminated whole-character prefix,
  full composed byte count in `TextLengthPtr`, and no new diagnostic record;
  null buffer and `BufferLength` 0 succeed with the same length; negative
  `BufferLength` is `SQL_ERROR`.
- Update every existing ABI assertion on `SQL_DIAG_MESSAGE_TEXT` or
  `SQLGetDiagRec` message text to include the composed prefix and length
  (including `get_diag_field_record_fields_through_the_dll` and
  `failed_driver_connect_w_answers_the_dm_copy_sequence`).
- B1: no new test required; the existing ABI tests in
  `sdk/abi-tests/tests/statement_execution.rs` remain the oracle.

### DM tier

No DM change is required. The message prefix is visible through `odbc32.dll`
(the DM copies the driver's message text with `SQLGetDiagFieldW`/
`SQLGetDiagRecW`); the DM tier is operator/CI-run.

## Replay plan

- `DriverApi` methods needed: none. No baseline scenario is added, so
  `test-harness/src/lib.rs`, `SUPPORTED_CALLS`, and `KNOWN_CALLS` are
  unchanged.
- Replay test location and scenario filter: unchanged
  (`test-harness/tests/function_baselines.rs`, flex/portable set).
- Existing scenarios keep their outcomes, except the D4 `01S01` order:
  the captured `extended_fetch_all_rows_error` scenario records SQLSRV32
  returning `01S01` first for each failed row, while D4 ranks the row error
  `22002` before `01S01`, so that scenario moves out of the golden set into
  `PENDING_REPLAY` as a documented capture deviation (the reference decides
  the rank order). The message-prefix change affects only text assertions, and
  the replay matcher does not match diagnostic message text; the `diag_rec_*`
  scenarios (including `diag_rec_iteration` in `PENDING_REPLAY` for its
  unrelated `HY011` vs `HY092` deviation) and `set_env_attr_invalid_attribute`
  are unchanged. `connect_empty_connection_string` already expects `08001` and
  is unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: adds
  `extended_fetch_all_rows_error` (capture deviation: SQLSRV32 reports `01S01`
  first for each failed row; flex per D4 ranks the row error `22002` before
  `01S01`). No entry is removed.
- Task `per-row-diagnostic-ordering-beyond-01s01` adds or removes no
  `PENDING_REPLAY` entry and does not change the golden list: its scenarios are
  host-only (unit, SDK conformance, ABI) and `extended_fetch_all_rows_error`
  stays pending with the same reason. The first-record assertions of golden
  scenarios are unchanged (the only conflicting first record is that pending
  capture deviation).
- Every scenario in this spec is host-local (`none / portable`) and has no
  `ScenarioDefinition`: `REQUIRED_SCENARIOS` and `test-data/expected/*` are
  unchanged. The direct-FFI ABI tests and unit tests are the oracle.
- Outcomes: every scenario row above is green in the named unit/ABI test once
  the coder implements the contract (the spec-only fixture commit carries no
  tests; the tests land with the implementation commit), except
  `b1_sql_max_statement_len_and_cap_verified` which is already green on the
  fixture commit and requires no code change; and the two `SQLExtendedFetch`
  rows which add a host unit/conformance assertion to the existing
  extended-fetch suite.

## Shared-file updates (coder)

- `sdk/src/odbc/diag.rs`: add `GENERAL_ERROR_STATE`/`GENERAL_WARNING_STATE`,
  `Severity`, `DiagOrigin`, `sanitize_state`; remove/replace `state_bytes`'s
  padding/truncation; add `origin` to `DiagRecord` (`new` = Host,
  `from_reply` = Sidecar); change `push`/`push_record` to take `Severity`;
  apply rank insertion and the newest-warning eviction rule in the shared
  bounded insertion helper; sanitize and suffix on every entry point; keep
  `set`/`set_warning`/`set_records`/`set_reply`/`push_reply` signatures (with
  origin/sanitize changes) and `MAX_RECORDS = 16`.
- `sdk/src/odbc/ffi/strings.rs`: add the `SQLSMALLINT` whole-character ANSI
  writer; leave `write_bytes` and `write_output_string_whole_chars` behavior
  unchanged.
- `sdk/src/odbc/ffi/diagnostics.rs`: compose the prefix per record origin and
  the owning handle's connection `cached_dbms_name()` (reuse/extend
  `connection_identity`); use the new writer for `SQLGetDiagRec`
  MessageText and `SQLGetDiagField(SQL_DIAG_MESSAGE_TEXT)`; pass the composed
  text to the wide paths; update the existing exact-message tests.
- `sdk/src/odbc/connect.rs`: change the four `is_auth_failure()` mappings to
  `SqlState::UnableToConnect` (collapse the two identical branches); add the
  auth-failure test(s).
- `sdk/src/odbc/ffi/connection.rs` and `sdk/src/odbc/info.rs`: map
  `InfoError::NoEnvironment` to `08S01`; update the variant doc comment; add
  the mapping test.
- `sdk/src/odbc/ffi/env.rs`: keep `set_env_attr` `08S01`; update the
  mid-session auth test to `08001` and pin `SQLSetEnvAttr` `08S01`.
- `sdk/src/error.rs`: update the `is_auth_failure` doc comment.
- `sdk/src/odbc/ffi/statement/fetch.rs`: reorder the extended-fetch row group
  (error records, `01S01`, warning records); keep the 3.x direct path.
- `sdk/src/odbc/ffi/statement/array.rs`, `attributes.rs`, `exec.rs`,
  `fetch.rs`, `sdk/src/odbc/response.rs`, `sdk/src/odbc/result_set.rs`, and
  every `push`/`push_record` caller: pass the explicit `Severity` matching
  the record kind (class `01` warning; otherwise error), and mark
  reply-derived records `Sidecar` (`response.rs` sets it on reply-derived
  records; `auth.rs` and `info.rs` record sidecar reply failures through the
  `set_reply`/`push_reply` paths, which set `Sidecar`).
- `sdk/abi-tests/tests/diagnostics.rs`: add the three ABI tests; update exact
  message/length assertions. No new constants are expected unless the tests
  need `SQL_DIAG_*` values already present in `common/mod.rs`.
- Update every existing unit/conformance test that asserts the old `08S01`
  auth mapping, the old FIFO eviction for warnings, or exact diagnostic
  message text.
- Docs: the files listed below.

## Docs updates (coder)

- `docs/audits/compliance/agreed-findings.md`: update C4-8, C4-10, C4-11, C4-12, and
  C4-14 to resolved by `phase-10-part-6-diagnostics` with this spec and the
  named tests (C4-14 records B1 already satisfied by #817 and verified here;
  C4-11 records `cancel.rs` unchanged by ADR 0002 and `SQLSetEnvAttr` kept at
  `08S01`). Update the task ledger lines around `10-wire-evolution` (D2, D4,
  D5, D6) to note the Part 6 completion and D3 landed separately.
- `docs/archive/deferred/archive/2026-12.md`: update
  `DEF-2026-12-16-phase-10-part-6-diagnostic-completeness` to record that D3
  landed in `sql-get-diag-field-record-fields` and D2/D4/D5/D6 are now
  resolved by this spec (B1 already resolved by `10-statement-text-cap`/#817);
  `DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` was later resolved
  by task `per-row-diagnostic-ordering-beyond-01s01` (cross-row row-number
  ordering, fetch row numbers, configurable fetch cap; see the phase-9 spec
  section above).
- `docs/archive/deferred/open.md`: no Part 6 completeness entry is open;
  `DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` was removed when
  task `per-row-diagnostic-ordering-beyond-01s01` resolved it.
- `docs/developer/conformance-matrix.md`: update rows 111-114
  (`SQLGetDiagRec`, `SQLGetDiagRecW`, `SQLGetDiagField`, `SQLGetDiagFieldW`)
  with SQLSTATE sanitization and raw-state suffix, rank ordering/eviction and
  `01S01` order, the `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` prefix, the
  whole-character ANSI truncation, and the new tests; note B1's
  `SQL_MAX_STATEMENT_LEN` remains 33,521,664 if the matrix has a related row.
- `docs/test-specs/phase-10/wire-evolution.md`: Part 3's "evicting the oldest"
  is superseded by D4: the sink caps at `MAX_RECORDS = 16`, inserts by rank
  (error, class 02, warning), evicts the newest warning before any error, and
  never downgrades `SQL_ERROR`; the test-matrix row "17th evicts the oldest"
  becomes the D4 rules (all-error FIFO, warning eviction); record that
  diagnostics text is prefixed and whole-character truncated per this spec.
- `docs/test-specs/phase-5/sql-get-diag-rec-w.md` and
  `docs/test-specs/phase-5/sql-get-diag-field-w.md` (where they restate the
  message text or truncation rules): add a short note pointing at this spec
  for the D6 prefix and whole-character ANSI truncation, and D2 sanitization.
- `docs/archive/agent-changes/phase-10-part-6-diagnostics-rules.md` (new operator
  draft; the lane cannot write `.claude/`): follow
  `docs/archive/agent-changes/sql-get-diag-field-record-fields-rule.md`. Two targets:
  1. `.claude/rules/odbc-behavior.md`, the diagnostics bullet (last bullet).
     Replace it so it states: SQLSTATE is sanitized to five `[0-9A-Z]` bytes
     with the class matching severity (`HY000`/`01000` fallback, raw value
     kept in the message); records are ranked error, class 02, warning, capped
     at 16 with the newest warning evicted first and `SQL_ERROR` preserved;
     `SQLExtendedFetch` puts a row's error record before `01S01` and `01S01`
     before warning detail; `SQLConnect`/`SQLDriverConnect` auth rejection is
     `08001`, `SQLGetInfo` no-environment is `08S01`, `SQLSetEnvAttr` stays
     `08S01`, cancel transport stays `08001`; message text is prefixed
     `[Flex Connect][flex-odbc]` for host records and
     `[Flex Connect][flex-odbc][<SQL_DBMS_NAME>]` for sidecar records when
     `SQL_DBMS_NAME` is cached (two-element otherwise; ENV always
     two-element), ANSI truncation keeps whole characters, and
     `SQL_MAX_STATEMENT_LEN` reports 33,521,664 with over-cap statement text
     `HY000`. Keep the existing fields/wide/DM-copy text intact.
  2. `.claude/rules/wire-protocol.md`, the multi-record diagnostics bullet:
     replace "The host caps the retained records at `MAX_RECORDS = 16`,
     evicting the oldest, and a `push` never downgrades an existing
     `SQL_ERROR` to `SQL_SUCCESS_WITH_INFO`." with the ranked insertion,
     newest-warning-first eviction, 16 cap, and `SQL_ERROR` preservation; no
     wire format changes. Include the verbatim before/after text in the draft
     as the precedent does.

## Conflicts / pending

- **No SQL Server capture exists** for these rules and CI has no SQL Server.
  The unit tests and direct-FFI ABI tests are the oracle; the capture-based
  replay set is unchanged.
- **Reference tension on `01S01` order.** The SQLFetchScroll/SQLExtendedFetch
  error-handling text asks for `01S01` as the first record of a row's group,
  while SQLGetDiagField "Sequence of Status Records" ranks a row's error
  record above class 01. Agreed finding C4-10 adjudicates this: push the row
  error record before `01S01`. A warning-only row still opens with `01S01`.
  The cross-row ordering and fetch cap were resolved on 2026-12-23 by task
  `per-row-diagnostic-ordering-beyond-01s01` (see the phase-9 spec section);
  the SQLSRV32 capture scenario `extended_fetch_all_rows_error` remains an
  explicit `PENDING_REPLAY` capture deviation because the capture returns
  `01S01` first for each failed row while flex returns each row as
  `[22002, 01S01]`, grouped by row number.
- **Prefix when `SQL_DBMS_NAME` is unknown.** The reference requires the
  brackets and defines the data-source element but leaves the source of the
  identifier driver-defined. The host uses `[<SQL_DBMS_NAME>]` only when the
  connection has a cached non-empty `SQLGetInfo(SQL_DBMS_NAME)` value and
  otherwise the two-element form `[Flex Connect][flex-odbc]`; an ENV handle
  always uses the two-element form. This is a host choice, pinned in the
  tests.
- **Where the prefix lives.** It is composed at read time from the record's
  origin and the connection's current cache, so it is not in the stored 4 KiB
  message and not on the wire. A later cached `SQL_DBMS_NAME` changes the
  prefix of an already-stored record.
- **D2 scope on reply lists.** A sidecar reply's `diagnostics` list can carry
  both error-class and warning-class records under one return code; each list
  record is sanitized by its own raw class (class `01` warning, otherwise
  error), while the single-record fallback and host entry points use the
  explicit severity. The return code set by `set_reply` is not changed by a
  list record's class.
- **`SQLSetEnvAttr` stays `08S01`.** Appendix A lists `08001` only for the
  three connect functions and lists `08S01` for `SQLSetEnvAttr`; the env
  handshake is established at allocation, so the env-side auth rejection is
  not changed to `08001`.
- **B1 is already implemented** (commit `39760752`, #817). Nothing is
  re-implemented; the spec verifies the constants, the reported value, and the
  `HY000` over-cap behavior and records the archived deferred entry as already
  resolved.
- **B2 is not reopened.** Only the diagnostic ANSI text paths use the
  whole-character writer; `write_bytes` and all other callers keep their
  existing behavior.
- **Dead `InfoError::NoEnvironment`.** The variant has no construction site in
  the current tree; the mapping is changed defensively and tested through the
  mapping helper.
- **DM tier is operator/CI-run.** No DM harness file changes are needed.

## Resolved / out of scope

1. **D3 (remaining `SQLGetDiagField` fields)** is out of scope; already
   completed by `sql-get-diag-field-record-fields`.
2. **B2 (systemic `write_bytes` DBCS truncation)** is out of scope; recorded
   and not reopened.
3. **Protocol changes** are out of scope; origin is host-side, and the wire
   `Diagnostic` is unchanged.
4. **New baseline scenarios** are out of scope; no SQL Server capture exists.
5. **`cancel.rs` `08001`** stays by ADR 0002.
6. **`auth.rs` OAuth `STATE_TRANSPORT` `08S01`** stays.
7. **Raising `MAX_RECORDS` or cross-row diagnostic ordering** is no longer
   deferred: task `per-row-diagnostic-ordering-beyond-01s01` resolved
   `DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01` on 2026-12-23 with
   row-number-first ordering in `insert_record`, per-row fetch
   `SQL_DIAG_ROW_NUMBER`, and the fetch-scoped cap (see the phase-9 spec
   section). The `extended_fetch_all_rows_error` capture remains the documented
   `PENDING_REPLAY` deviation. `SQL_DIAG_COLUMN_NUMBER` for fetch records
   remains -1 (deferred).
8. **Lowercasing/upper-casing or repairing malformed sidecar SQLSTATEs** is out
   of scope; a rejected raw value is replaced by the severity fallback and
   recorded in the message text.
9. **`SQL_DIAG_CLASS_ORIGIN` for class `HY`** follows ADR 0035: `"ISO 9075"`
   for class `HY`/`HYTxx`, `"ODBC 3.0"` for class `IM` only, and an explicit
   sidecar value passes through unchanged. Task `sql-diag-class-origin-hy-iso`
   implements it; this spec's fields and behavior are otherwise unchanged. The
   existing `diag_message_prefix_through_the_dll` HY092 class-origin assertion
   reads `"ISO 9075"` (was `"ODBC 3.0"`).
