---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/convert/**"
  - "sdk/src/odbc/convert/**/*"
  - "sdk/src/odbc/ffi/statement/**"
  - "sdk/src/odbc/ffi/statement/**/*"
  - "sdk/abi-tests/tests/statement_describe.rs"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC fetch metadata and SQLGetData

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
  `ColumnCountPtr` is not dereferenced (the captured behavior is
  undefined/reference-only).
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
  expects `-1` (recorded deviation, `docs/deferred.md`). A prepared but not
  executed statement, a never-executed or failed execute, and a statement whose
  executed cursor was closed with `SQLCloseCursor` or `SQLFreeStmt(SQL_CLOSE)`,
  is `SQL_ERROR`/`HY010`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Later fetches do
  not change the cached count. A null `RowCountPtr` is guarded, never
  dereferenced.
- `SQLGetData` reads the buffered `Page` without IPC. A never-executed/no-result
  statement, including a prepared but not executed statement, is `HY010`; an
  executed statement without a fetched row (nothing
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. A forward-only cursor with a rowset
  size greater than 1 is `HY109`; a scrollable block rowset reads the
  positioned row (the first row of the rowset after a fetch, or the row named
  by `SQLSetPos(SQL_POSITION)`), and a positioned row that was deleted or
  could not be fetched is `HY109` (ADR 0010 decision 15). The ANSI entrypoint
  supports the C targets in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`: `SQL_C_CHAR`,
  `SQL_C_WCHAR`, the integer family (`STINYINT` through `UBIGINT`),
  `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, `SQL_C_TYPE_DATE`/`TIME`/
  `TIMESTAMP` (with the ODBC 2.x `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP`
  identifiers 9/10/11 selecting the same structures), `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and every `SQL_C_INTERVAL_*`; `SQL_C_DEFAULT`
  resolves to the column's default C type (`HYC00` when the SQL type has no
  default). Character-to-numeric/temporal parsing and binary/GUID-to-character
  rendering follow the appendix tables. Fixed targets ignore `BufferLength`,
  write exactly the C type's size, and report that size as the indicator.
  Character targets use `BufferLength` bytes, NUL-terminate, and report the
  converted byte length available before this call's truncation (the remaining
  length on a continuation). `SQL_C_WCHAR` is UTF-16LE and both its
  `BufferLength` and indicator are bytes. A NULL cell sets `SQL_NULL_DATA` and
  returns `SQL_SUCCESS`; a null `StrLen_or_IndPtr` on NULL data is
  `SQL_ERROR`/`22002` before the column is consumed. A successful read consumes
  the column, so any later read of that column is `SQL_NO_DATA`, whatever the C
  target. Character text is
  canonical ODBC: bit `0`/`1`, decimals at their exact scale, doubles in
  shortest round-trip form, and timestamps `YYYY-MM-DD HH:MM:SS[.f...]` using
  the column's fractional digits. Error precedence: an unknown C identifier is
  `HY003`; `SQL_C_BINARY` converts every representable source family to the
  canonical little-endian image (character ANSI/UTF-16LE text bytes with the
  entrypoint's `01004` part read, exact numeric at its natural width or exact
  decimal text, approximate IEEE-754 LE, one bit byte, and the temporal
  `SQL_C_TYPE_*` struct bytes), and the non-character families reject an
  undersized buffer with `22003`; a source/target
  pair the appendix does not define is `07006`;
  whole-part loss is `22003`; fractional truncation is `01S07`; right
  truncation is `01004`. A negative buffer length is `HY090` and a null target
  is `HY009`. Column 0 is the bookmark column (ADR 0010 decision 12): with
  bookmarks off it is `07009`; a non-bookmark C target is `HY003`; a variable
  bookmark is 8 little-endian bytes and a fixed bookmark 4 bytes; a
  forward-only row has no bookmark and sets `SQL_NULL_DATA` (a null indicator
  is `22002`). Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character and binary part reads continue,
  and fetch/execute/page replacement reset the read. A consumed column —
  including a NULL cell — answers `SQL_NO_DATA` for every target. `SQLGetData`
  still reads a cell for a column that is also bound (the captured
  bound-column `07009` is Driver-Manager-only). There is no `SQLGetDataW`;
  `SQL_C_WCHAR` is the wide result target.
