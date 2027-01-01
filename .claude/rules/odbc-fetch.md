---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/ffi/statement/fetch.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/abi-tests/tests/statement_describe.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "docs/test-specs/phase-1/**"
  - "docs/test-specs/phase-1/**/*"
  - "docs/test-specs/phase-2/**"
  - "docs/test-specs/phase-2/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/FetchScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/MetadataScenarios.cs"
---

## ODBC fetch and result metadata

- `SQLFetch` advances the cursor over the `Page` buffered by the last
  successful execute, keeping the statement's `Result` metadata. No open cursor
  (nothing executed, or a statement with no result set) → `SQL_ERROR`/`HY010`; a
  buffered row → `SQL_SUCCESS`; the end of the result set → `SQL_NO_DATA`, and
  further fetches stay `SQL_NO_DATA`. `FetchRequest { connection_id,
  statement_id, max_rows: PAGE_SIZE }` is sent only when the buffered page
  reports `has_more`; a transport failure is `08S01` with the
  sidecar shut down. Do not hold an object lock across the round trip. When a
  row is positioned, `SQLFetch` writes every ARD binding in column order with
  the `SQLGetData` conversion matrix (NULL data with no indicator is
  `22002`; character truncation is `SQL_SUCCESS_WITH_INFO`/`01004` with the
  converted length). `SQLFetch` landed early in Phase 2 (ADR 0045 D19), before
  `SQLExecute`.
- `SQLFetchScroll` positions and fetches a rowset over the static snapshot or
  the forward-only buffer. `SQL_FETCH_NEXT` is always available; `FIRST`,
  `LAST`, `PRIOR`, `ABSOLUTE`, and `RELATIVE` require the sidecar's static
  cursor. `SQL_FETCH_BOOKMARK` is supported on a static cursor with
  `SQL_ATTR_USE_BOOKMARKS` on and starts the rowset at the bookmark read from
  `SQL_ATTR_FETCH_BOOKMARK_PTR` plus the call's offset; a null pointer, a zero
  bookmark, or one outside the snapshot is `HY111`, while bookmarks off, or a
  forward-only/non-scrollable cursor, is `HY106`. An invalid orientation,
  `SQL_FETCH_RESUME`, and any other non-NEXT orientation on a forward-only or
  non-scrollable cursor are `HY106`; an executed statement with no result set
  is `24000`; an overlap with the start of the result is `01S06`; `SQL_NO_DATA`
  writes rows-fetched 0 and leaves the row statuses untouched. A static fetch
  reports the cursor's own positioned changes: `SQL_ROW_UPDATED` for a row
  updated by this cursor (current cells written into the bound buffers),
  `SQL_ROW_DELETED` for a row deleted by this cursor (data buffers untouched,
  `SQLGetData` on the row is `HY109`, counted as fetched). A conversion warning
  or error keeps `SQL_SUCCESS_WITH_INFO`/`SQL_ERROR` precedence. `SQL_ROW_ADDED`
  remains call-status only because inserted rows do not join the snapshot
  (ADR 0040). A refresh or delete overrides a redisplayed stale update status.
  Bound-row and transport SQLSTATEs are `SQLFetch`'s.
- `SQLExtendedFetch` is the ODBC 2.x rowset entrypoint over the same
  positioning engine (ADR 0010 decision 7). `SQL_ROWSET_SIZE` and
  `SQL_ATTR_ROW_ARRAY_SIZE` both set the rowset size; the call's `RowCountPtr`
  and per-row status array replace the 3.x attribute outputs, which are left
  untouched. `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored. `SQL_FETCH_BOOKMARK`
  takes `FetchOffset` itself as the 4-byte fixed bookmark and ignores
  `SQL_ATTR_FETCH_BOOKMARK_PTR`; a zero or out-of-range bookmark is `HY111`.
  A per-row warning is `SQL_ROW_SUCCESS` and an all-error rowset is
  `SQL_SUCCESS_WITH_INFO`, each opening its diagnostic group with `01S01`.
  Mixing with `SQLFetch` or `SQLFetchScroll` on one cursor is `HY010`.
- `SQLNumResultCols` is host-local and reads the statement's IRD record count; it
  sends nothing to the sidecar. A successful prepare or execute reports the IRD
  count (0 for a prepared or successfully executed non-query); a statement that
  is neither prepared nor executed, and a directly executed statement whose
  cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`, is
  `SQL_ERROR`/`HY010`; closing an executed prepared statement's cursor
  restores the prepared IRD, so the prepared count is available again. A stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Closing with no
  open cursor has no effect on the count: `SQLFreeStmt(SQL_CLOSE)` succeeds and
  preserves a prepared count, while `SQLCloseCursor` reports `24000`. A null
  `ColumnCountPtr` is `SQL_ERROR`/`HY009` on direct FFI (the general ODBC
  null-output rule; the reference is silent and lists no `HY009`), checked
  after the state check so a never-executed statement with a null pointer is
  `HY010`; the Driver Manager/SQL Server capture returns `SQL_SUCCESS` with no
  write and stays a documented deviation (`num_result_cols_null_output`,
  flex/dm).
- `SQLDescribeCol` is host-local and reads the statement's IRD record; it sends
  nothing to the sidecar. It maps `name`/`type_code`/`column_size`/
  `decimal_digits`/`nullability` to `ColumnName`/`NameLengthPtr`, `DataTypePtr`,
  `ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` (the IRD tri-state:
  `SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2; an absent
  wire `Column.nullability` derives 0/1 from the legacy `nullable` bool). A
  statement that is neither prepared nor executed, or
  whose directly executed cursor was closed, is `HY010`; closing an executed
  prepared statement's cursor restores the prepared IRD, so the described
  columns are available again. A prepared or executed non-query is
  `07005` (checked before the column index); column 0 is the bookmark column
  (ADR 0010 decision 14), describeable once the statement has a result set and
  `07009` only while bookmarks are off; a number past the result columns is
  `07009`; a negative
  `BufferLength` is `HY090`; a stale handle or disconnected connection is
  `SQL_INVALID_HANDLE`. The ANSI name is encoded in the active code page, at
  most `BufferLength` bytes including the NUL, and `NameLengthPtr` is the
  untruncated byte length; truncation is `SQL_SUCCESS_WITH_INFO`/`01004`. A null
  `ColumnName` writes no name but still sets `NameLengthPtr`. Null output
  pointers are guarded, never dereferenced. The wide form, `SQLDescribeColW`,
  encodes `ColumnName` as UTF-16LE, counts `BufferLength`/`NameLengthPtr` in
  `SQLWCHAR` units, and truncates pair-safely with the same `01004` warning;
  `ColumnSizePtr` stays a character count.
- `SQLColAttribute` is host-local and reads the statement's IRD field; it sends
  nothing to the sidecar. `SQL_DESC_COUNT` reports the IRD record count and
  ignores `ColumnNumber`; a prepared or executed non-query reports 0 for the
  count and `07005` for every other field. A statement that is neither prepared
  nor executed, or whose directly executed cursor was closed, is `HY010`;
  closing an executed prepared statement's cursor restores the prepared IRD,
  so its fields are available again. Column 0 is the bookmark column (ADR 0010
  decision 14), describeable once the statement has a result set and `07009`
  only while bookmarks are off; a number past the result columns is `07009`;
  an unknown field identifier is `HY091`; a negative `BufferLength` on a
  character field is `HY090` and a numeric field ignores it; a stale handle or
  disconnected connection is `SQL_INVALID_HANDLE`.
  Character fields use `CharacterAttributePtr`/`BufferLength`/`StringLengthPtr`
  and numeric fields use `NumericAttributePtr`; the unused arguments are
  ignored. ANSI text is encoded in the active code page at most
  `BufferLength` bytes including the NUL, `StringLengthPtr` is the untruncated
  ANSI byte count, truncation is `SQL_SUCCESS_WITH_INFO`/`01004`, and a null
  `CharacterAttributePtr` writes no text but still sets the length. Derived
  fields (`DISPLAY_SIZE`, `OCTET_LENGTH`, the `SQL_COLUMN_*` aliases, and the
  informational fields) follow the captured table in
  `docs/test-specs/phase-1/sql-col-attribute.md`; BIT is treated as exact
  numeric. The detail fields (`SQL_DESC_TYPE_NAME`, `SQL_DESC_LOCAL_TYPE_NAME`,
  the base catalog/schema/table/column names, `SQL_DESC_UPDATABLE`,
  `SQL_DESC_SEARCHABLE`, `SQL_DESC_CASE_SENSITIVE`,
  `SQL_DESC_AUTO_UNIQUE_VALUE`, `SQL_DESC_FIXED_PREC_SCALE`,
  `SQL_DESC_UNSIGNED`, `SQL_DESC_NUM_PREC_RADIX`) report the supplied
  `Column.detail` value when present, else the derived fallback
  (`docs/test-specs/phase-10/column-detail-metadata.md` Part 3); a present
  malformed numeric detail value rejects the result with `HY000`. Null output
  pointers are guarded. The wide form, `SQLColAttributeW`,
  writes `CharacterAttributePtr` as UTF-16LE and counts `BufferLength` and
  `StringLengthPtr` in **bytes** (not `SQLWCHAR` units, unlike
  `SQLDescribeColW`); `BufferLength` must be even, and a negative or odd value
  on a character field is `HY090` with nothing written. Numeric fields,
  including `SQL_DESC_COUNT`, ignore the character arguments entirely, so a
  negative or odd `BufferLength` there succeeds. Truncation keeps
  `BufferLength - 2` bytes of whole units, is pair-safe, and warns `01004`; a
  null `CharacterAttributePtr` or a zero `BufferLength` writes no text but still
  reports the byte count.
- `SQLRowCount` is host-local and reads the count cached by the last successful
  execute; it sends nothing to the sidecar. The count is fixed when the result
  is installed: a searched DML caches `OperationResponse.affected_rows` (an
  explicit `0` accompanies the `SQL_NO_DATA` reply for a zero-row DML); a
  searched DML whose count the backend cannot report sets
  `OperationResponse.affected_rows_unavailable`, and the host caches `-1`
  (`UNKNOWN_ROW_COUNT`) instead of the page fallback; a reply
  without a count uses `0` when the initial result page is empty (a zero-row
  SELECT), `-1` for a non-empty SELECT, `-1` for a successful direct non-query,
  and `0` for a prepared non-query executed by `SQLExecute`. A prepared searched
  DML whose reply omits the count therefore caches `0` where the reference
  expects `-1` (recorded deviation, `docs/tracking/items/`). A prepared but not
  executed statement, a never-executed or failed execute, and a statement whose
  executed cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`,
  is `SQL_ERROR`/`HY010`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Later fetches do
  not change the cached count. A null `RowCountPtr` is guarded, never
  dereferenced.
