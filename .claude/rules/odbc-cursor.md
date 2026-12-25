---
paths:
  - "sdk/src/odbc/result_set.rs"
  - "sdk/src/odbc/ffi/statement/fetch.rs"
  - "sdk/src/odbc/ffi/statement/bulk.rs"
  - "sdk/src/odbc/ffi/statement/array.rs"
  - "sdk/src/odbc/ffi/statement/mod.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "docs/test-specs/**"
  - "docs/test-specs/**/*"
  - "tools/sqlserver-baseline/**"
  - "tools/sqlserver-baseline/**/*"
---

## ODBC cursors and positioned operations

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
  converted length). `SQLFetch` landed early in Phase 2 (roadmap D19), before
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
  writes rows-fetched 0 and leaves the row statuses untouched. Bound-row and
  transport SQLSTATEs are `SQLFetch`'s.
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
- `SQLSetPos` is ANSI only (the reference defines no wide form) and operates
  on the open static snapshot: `SQL_POSITION` is host-local, while
  `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` send
  `SetPosRequest { connection_id, statement_id, row_number (1-based absolute
  row), operation, lock_type, repeated SetPosValue { column, value } }` only
  when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never crosses
  the wire. It is exported and reported by `SQLGetFunctions` regardless of the
  capability. Validation order: an unexecuted statement is `HY010` and an
  executed statement with no open cursor is `24000`; an unknown
  `Operation`/`LockType` is `HY092`; `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK` are
  `HYC00`; `SQL_ADD` is the bulk-add alias when effective bulk write capability
  is present (rowset size `N`, `RowNumber = 0` inserts all elements,
  `RowNumber = n` inserts element `n`, `n = rowset_size + 1` is the extra
  element, `n > rowset_size + 1` is `HY107`, `LockType` must be
  `SQL_LOCK_NO_CHANGE`); without the capability it stays `HYC00` (routed before
  the cursor checks, so a forward-only cursor is `HYC00`, not `HY109`, but
  `bulk_position_undefined` still returns `HY109` first); a forward-only cursor
  is `HY109`; a static cursor with no positioned rowset is `24000`; `RowNumber`
  0 with `SQL_POSITION` is `HY109`; `RowNumber = 0` with
  `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` requires `supports_set_pos` and
  effective bulk capability (existing cursor-shape checks — forward-only
  `HY109`, no positioned rowset `24000` — precede it); `RowNumber` past the
  rowset is `HY107`; a target row that was not fetched, was deleted, or lies
  past the snapshot is `HY109` and its status element becomes `SQL_ROW_ERROR`;
  UPDATE/DELETE at the effective `SQL_CONCUR_READ_ONLY` is `HY092`; and
  REFRESH/UPDATE/DELETE without the capability is `HYC00`. The row-operation
  array `SQL_ATTR_ROW_OPERATION_PTR` applies only to multirow
  `SQL_UPDATE`/`SQL_DELETE` (`SQL_ROW_IGNORE` excludes an element; a null
  pointer or any other value proceeds; `REFRESH_ROWS` targets all `N`), rows
  with `SQL_ROW_NOROW`/`DELETED`/`ERROR` or not in the snapshot are per-row
  `HY109` for update/delete and skipped for refresh (deleted status remains),
  current row and `SQL_ATTR_ROW_NUMBER` are unchanged, and rows fetched is the
  targeted count. After any wire-reaching bulk call, positioned `SQLSetPos`
  returns `HY109`; the flag clears on `SQLFetch`/`SQLFetchScroll` (including
  `SQL_NO_DATA`), cursor close, a new execute, and `SQLPrepare`. An UPDATE cell
  follows the reference: `SQL_NULL_DATA` sends a null cell,
  `SQL_COLUMN_IGNORE` omits the column, a data-at-execution length
  (`SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC`) enters the single-row column
  data-at-execution flow (returns `SQL_NEED_DATA` with no request;
  `SQLParamData` reports the bound `TargetValuePtr` address, `SQLPutData`
  supplies chunks, and the final `SQLParamData` performs the update;
  `SQLCancel` ends the sequence), a null data pointer with length 0 is `HY009`
  (host-defined: the reference is silent), a null data pointer with any other
  non-NULL/non-ignore/non-data-at-execution length (including `SQL_NTS`) is
  `HY090`, with a non-null data pointer `SQL_NTS` reads NUL-terminated data
  for `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and any other negative length
  is `HY090`, and no updatable column is `21S02`. `SQL_COLUMN_IGNORE` is `-6`
  (`sqlext.h`: `SQL_IGNORE`, `SQL_COLUMN_IGNORE SQL_IGNORE` for ODBC 3.x; the
  phase-9 constant was corrected from `-3`). Multirow
  `SQLSetPos(SQL_UPDATE, RowNumber = 0)` and the `SQLSetPos(SQL_ADD)` alias
  follow the same column data-at-execution flow for their targeted rows. The
  status array is updated
  (`SQL_POSITION` unchanged; `SQL_REFRESH` `SQL_ROW_SUCCESS`; `SQL_UPDATE`
  `SQL_ROW_UPDATED`; `SQL_DELETE` `SQL_ROW_DELETED`; failure
  `SQL_ROW_ERROR`); a REFRESH reply installs its one-row `Page` and makes it
  the current row, and UPDATE/DELETE reply `affected_rows = 1`. Every operation
  positions the cursor on `RowNumber` (ADR 0010 decision 13), and UPDATE
  refreshes the buffered row from the updated rowset element. A
  sidecar rejection is mapped through the reply, an unexpected reply is
  `HY000`, and a transport failure is `08S01` with the sidecar shut down.
- `SQLBulkOperations` is ANSI only (no wide form): `SQL_ADD`,
  `SQL_UPDATE_BY_BOOKMARK`, `SQL_DELETE_BY_BOOKMARK`, and
  `SQL_FETCH_BY_BOOKMARK` over an open static snapshot, effective when the
  sidecar advertises `supports_bulk_operations` with `supports_static_cursor`
  (writes also need `supports_set_pos`; by-bookmark operations also need
  `supports_bookmarks`). Fixed validation order: `SQL_INVALID_HANDLE`/need-data
  `HY010` -> not executed `HY010` -> no open cursor `24000` -> invalid operation
  `HY092` -> forward-only `HYC00` -> no effective capability `HYC00` ->
  read-only write `HY092` (fetch allowed) -> by-bookmark with bookmarks off or
  column 0 unbound `HY092` -> `SQL_ADD` bound column past the result `07009` ->
  no updatable bound column `21S02` -> per-row bookmark/value rules (`HY111`
  zero/null/out-of-range bookmark, `HY109` deleted bookmark, `SQL_NTS` accepted
  as NUL-terminated on `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` with any
  other negative length `HY090`, `HYC00` data-at-execution, `HY009` null data
  pointer on a non-NULL/non-ignore column, per-row `21S02` all ignored;
  `SQL_COLUMN_IGNORE` (-6) omits, `SQL_NULL_DATA` is null). One budgeted
  `BulkRequest` maps per-row `BulkRowResult`s to row status
  (`SQL_ROW_ADDED`/`UPDATED`/`DELETED`/`SUCCESS`/`SUCCESS_WITH_INFO`/`ERROR`),
  rows fetched (`N` including errors), row-numbered diagnostics retained up to
  `MAX_RECORDS` 16, and variable-mode bookmark write-back for inserted rows
  (`SQL_UB_FIXED`/`SQL_UB_ON` writes none). Return code: `SQL_SUCCESS_WITH_INFO`
  for any `01xxx` warning (any count) or non-`01xxx` error on some-but-not-all
  rows; `SQL_ERROR` when every row fails (including `N = 1`) or on a
  whole-call error. A wire-reaching call sets `bulk_position_undefined`; a
  pre-request validation failure leaves it unchanged. `SQLSetPos` (any
  operation, including `SQL_ADD`) returns `HY109` while set; fetch, cursor
  close, execute, and prepare clear it. A bound column whose indicator is
  `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)` enters the column
  data-at-execution flow for `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`: the call
  returns `SQL_NEED_DATA` with no request or status/buffer/flag/cursor change,
  `SQLParamData` reports each targeted cell's bound `TargetValuePtr` address
  row-major (bound address + binding offset + (row - 1) x element size),
  `SQLPutData` supplies chunks under the parameter rules, the final
  `SQLParamData` assembles the values and performs the operation, and
  `SQLCancel` ends the sequence; `SQL_DELETE_BY_BOOKMARK` and
  `SQL_FETCH_BY_BOOKMARK` never enter `SQL_NEED_DATA`. `SQLExtendedFetch` then
  `SQLBulkOperations` on one cursor is `HY010`.
- Bookmarks are supported on a static (scrollable) cursor only, gated by the
  sidecar's `supports_bookmarks` hello bit (with `supports_static_cursor`;
  ADR 0010 decision 12). A bookmark is the row's 1-based position in the
  static snapshot; the variable form is 8 bytes little-endian and the fixed
  form the low 4 bytes, and both are driver-defined protocol values.
  `SQL_ATTR_USE_BOOKMARKS` and `SQL_ATTR_FETCH_BOOKMARK_PTR` are host-owned;
  column 0 is bindable and readable only with bookmarks on
  (`SQL_C_VARBOOKMARK`/`SQL_C_BINARY` in VARIABLE mode,
  `SQL_C_BOOKMARK`/`SQL_C_ULONG` in FIXED mode), and with bookmarks on the
  column-0 descriptor record is describeable once a result set exists
  (`SQLDescribeCol(0)`/`SQLColAttribute(0)`; ADR 0010 decision 14), `07009`
  only while bookmarks are off. `SQLGetInfo` adds the bookmark bits (see the
  `SQLGetInfo` bullet), and a bookmark is valid only while the snapshot cursor
  is open (`SQL_BOOKMARK_PERSISTENCE` 0). `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` end the snapshot; a later fetch is `HY010` (no
  open cursor) before any bookmark read.
