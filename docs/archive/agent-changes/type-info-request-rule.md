# SQLGetTypeInfo capability-gated catalog rules — applyable proposal

- Targets: `.claude/rules/wire-protocol.md`, `.claude/rules/wire-capabilities.md`,
  and `.claude/rules/odbc-info.md`
- Status: proposal for the operator (the implementation lane cannot write `.claude/`).
- Scope: the `get_type_info` envelope entry in `wire-protocol.md`, the
  capability bullet in `wire-capabilities.md`, and the `SQLGetTypeInfo` bullet
  in `odbc-info.md`. ADR 0026 adds no protocol version bump and no
  `ServerConfig` change.

## Apply step — `.claude/rules/wire-protocol.md`

1. In the envelope list, after "the setup engine's capability-gated `enumerate = 43`,"
   add "the capability-gated `get_type_info = 44`,".

2. In the sentence listing what the host sends, after "and `enumerate` (only from
   the setup engine's explicit probe, when the sidecar advertised
   `supports_enumeration`)" add ", and `get_type_info` (only when the sidecar
   advertised `supports_type_info`)".

3. In the catalog-requests paragraph, after the sentence ending "use `fetch`."
   add:

```markdown
`GetTypeInfoRequest { connection_id, statement_id, data_type, max_rows,
max_bytes }` carries the application's `DataType` unchanged (the host does not
apply `is_valid_sql_type` on this path); its reply is the existing
`OperationResponse` `Result`/`Page` and later pages use `fetch`.
```

4. In the page-carrying request list ("every page-carrying request
   (`ExecuteRequest`, `ExecDirectRequest`, `FetchRequest`, `MoreResultsRequest`,
   and the ten catalog requests)"), add `GetTypeInfoRequest` to the list.

5. In `.claude/rules/wire-capabilities.md`, insert the new bullet below
   immediately after the bullet that begins
   "Enumeration is negotiated by capability, not a protocol version bump:":

```markdown
- `SQLGetTypeInfo` is negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_type_info = 13` says the host can send the request and
  `HelloResponse.supports_type_info = 18` says the sidecar serves its own type
  catalog. The host sends `get_type_info = 44` only when the sidecar advertised
  the bit; absent or false keeps the host-local 18-row fallback with no request.
  The backend owns the 19 reference columns (optional columns may follow column
  19), the `DATA_TYPE` filtering and ordering, and the effective ODBC version
  family (ODBC 3.x reports datetime codes 91/92/93; ODBC 2.x reports 9/10/11
  and approximate-numeric `COLUMN_SIZE` 24/53). `SQL_ALL_TYPES` returns the
  published types, a valid ODBC type the backend does not publish returns the
  19 columns with zero rows, and an invalid value is a failed reply with
  `HY004`. The host does not sort, filter, or remap the rows. A successful
  reply clears prepared state; a backend rejection leaves the statement
  unchanged, while a malformed reply, timeout, cancel, transport failure, or
  unexpected reply clears the local prepared/result state. With
  `supports_static_cursor` and `supports_bookmarks`, the cursor sets 1-based
  `Row.bookmark` and honors `start_row`/`bookmark`/`bookmark_offset`.
```

## Apply step — `.claude/rules/odbc-info.md`

Replace the `SQLGetTypeInfo` bullet with:

```markdown
- `SQLGetTypeInfo` is capability-gated (ADR 0026). When the sidecar advertises
  `HelloResponse.supports_type_info`, the host sends `GetTypeInfoRequest
  { connection_id, statement_id, data_type, max_rows, max_bytes }` with
  `data_type` forwarded unchanged and installs the reply's `Result` and first
  `Page`; later pages use `fetch` keyed by `(connection_id, statement_id)`. The
  backend owns the 19 reference columns (optional columns after column 19), the
  filtering and ordering, and the effective ODBC version family: under ODBC
  3.x it reports datetime codes 91/92/93, under ODBC 2.x 9/10/11 and the 2.x
  approximate-numeric `COLUMN_SIZE` (24/53). `SQL_ALL_TYPES` returns the
  published types, a valid ODBC type the backend does not publish returns the
  19 columns with zero rows (`SQL_SUCCESS`), and an invalid value is a failed
  reply with `HY004`. The host does not sort, filter, or remap the rows. A
  successful reply clears prepared state (`SQLExecute` afterwards is `HY010`);
  a backend rejection leaves the statement unchanged; a malformed reply,
  timeout, cancel (including an in-flight cancel answered `HY008`), transport
  failure, or unexpected reply clears the local prepared/result state. The
  `SQL_NEED_DATA` (`HY010`), open-cursor (`24000`), and handle gates are shared
  with the fallback. With `supports_static_cursor`/`supports_bookmarks`, the
  cursor sets 1-based `Row.bookmark`, reports `row_count`/`first_row`, and
  honors `start_row`/`bookmark`/`bookmark_offset`. When the bit is absent or
  false, the host-local fallback is unchanged and sends nothing: it builds the
  host's basic-type catalog in `sdk/src/odbc/type_info.rs` with the reference's
  19 columns (`TYPE_NAME` through `INTERVAL_PRECISION`) and 18 ANSI-named basic
  types in `DATA_TYPE` order (`-9, -8, -7, -5, -3, 1, 3, 4, 5, 7, 8, 9, 10, 11,
  12, 91, 92, 93`, including both datetime families); approximate numerics
  report binary precision 24/53 with `NUM_PREC_RADIX` 2. `SQL_ALL_TYPES` (0)
  returns every type, a published code returns its row, and a valid ODBC SQL
  type outside the table returns the same 19 columns with zero rows
  (`SQL_SUCCESS`); any other value is `SQL_ERROR`/`HY004`. An open cursor is
  `SQL_ERROR`/`24000` before any state change; a stale handle or disconnected
  connection is `SQL_INVALID_HANDLE`. A successful call replaces the result and
  clears any prepared state, so a following `SQLExecute` is `HY010`, and
  installs the catalog IRD and page with the execute row-count rule (`-1` for a
  non-empty page, `0` for an empty one) for `SQLFetch`, `SQLGetData`,
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, and `SQLRowCount`.
  The wide form, `SQLGetTypeInfoW`, has the identical `(SQLHSTMT, SQLSMALLINT)`
  signature and no wide arguments, shares the capability-gated path and
  fallback, installs the identical 19-column result set (the character columns
  stay `SQL_VARCHAR`), and reaches the text through `SQL_C_WCHAR` in
  `SQLGetData`/`SQLBindCol`.
```
