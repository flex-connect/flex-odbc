# Bulk operations behavior rule — applied change

- Target: `.claude/rules/odbc-cursor.md` (`SQLSetPos`, `SQLBulkOperations`),
  `.claude/rules/odbc-attributes.md` (`SQL_ATTR_ROW_OPERATION_PTR`,
  `SQLSetEnvAttr`/`SQLGetEnvAttr`), `.claude/rules/odbc-info.md`
  (`SQLGetFunctions`, `SQLGetInfo`), and `.claude/rules/odbc-bind.md`
  (`SQLParamData`, `SQLPutData`).
- Status: applied 2026-12-24 by PR #966; split from `odbc-behavior.md` into
  the per-area rule files by PR #993 (2026-12-25).
- Scope: ADR 0040 / Phase 10 (`bulk-operations`) and the
  `data-at-execution-phase-gaps` follow-up (column data-at-execution flow and
  the `SQLSetEnvAttr` phase gate).

## Apply step 1 — `SQLSetPos` bullet

In the `- SQLSetPos is ANSI only...` bullet, replace the sentence saying
`SQL_ADD` is `HYC00` and the `RowNumber` 0 clauses with ADR 0040 behavior:

- `SQL_ADD` is the bulk-add alias when effective bulk write capability is
  present (rowset size `N`, `RowNumber = 0` inserts all elements, `RowNumber =
  n` inserts element `n`, `n = rowset_size + 1` is the extra element, `n >
  rowset_size + 1` is `HY107`, `LockType` must be `SQL_LOCK_NO_CHANGE`); without
  the capability it stays `HYC00` (routed before the cursor checks, so a
  forward-only cursor is `HYC00`, not `HY109`, but `bulk_position_undefined`
  still returns `HY109` first).
- `RowNumber = 0` with `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` requires
  `supports_set_pos` and effective bulk capability; existing cursor-shape
  checks (forward-only `HY109`, no positioned rowset `24000`) precede it. The
  row-operation array `SQL_ATTR_ROW_OPERATION_PTR` applies only to multirow
  `SQL_UPDATE`/`SQL_DELETE` (`SQL_ROW_IGNORE` excludes an element; a null
  pointer or any other value proceeds; `REFRESH_ROWS` targets all `N`), rows
  with `SQL_ROW_NOROW`/`DELETED`/`ERROR` or not in the snapshot are per-row
  `HY109` for update/delete and skipped for refresh (deleted status remains),
  current row and `SQL_ATTR_ROW_NUMBER` are unchanged, and rows fetched is the
  targeted count.
- After any wire-reaching bulk call, positioned `SQLSetPos` returns `HY109`;
  the flag clears on `SQLFetch`/`SQLFetchScroll` (including `SQL_NO_DATA`),
  cursor close, a new execute, and `SQLPrepare`.
- Replace the `SQL_UPDATE` value-rule sentence in the same bullet with the
  reference HY090 row: `SQL_NULL_DATA` sends a null cell, `SQL_COLUMN_IGNORE`
  omits the column, a data-at-execution length (`SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC`) enters the single-row column data-at-execution flow
  (returns `SQL_NEED_DATA` with no request; `SQLParamData` reports the bound
  `TargetValuePtr` address, `SQLPutData` supplies chunks, and the final
  `SQLParamData` performs the update; `SQLCancel` ends the sequence), a null
  data pointer with length 0 is `HY009` (host-defined: the reference is
  silent), a null data pointer with any other non-NULL/non-ignore/non-data-
  at-execution length (including `SQL_NTS`) is `HY090`, with a non-null data
  pointer `SQL_NTS` reads NUL-terminated data for
  `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and any other negative length is
  `HY090`, and no updatable column is `21S02`.
  `SQL_COLUMN_IGNORE` is `-6` (`sqlext.h`: `SQL_IGNORE`, `SQL_COLUMN_IGNORE
  SQL_IGNORE` for ODBC 3.x; the phase-9 constant was corrected from `-3`).
  Multirow `SQLSetPos(SQL_UPDATE, RowNumber = 0)` and the `SQLSetPos(SQL_ADD)`
  alias follow the same column data-at-execution flow for their targeted rows.

## Apply step 2 — new `SQLBulkOperations` bullet

Add before `- Bookmarks are supported...`:

```markdown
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
```

## Apply step 3 — `SQLSetStmtAttr` and info counts

- Add `SQL_ATTR_ROW_OPERATION_PTR` to the host-owned statement attributes
  (stored in the effective ARD header `SQL_DESC_ARRAY_STATUS_PTR`, any address
  including null; shared with ARD `SQLSetDescField`/`SQLGetDescField`; never
  forwarded; read at call time for multirow `SQLSetPos`, ignored by
  `SQLBulkOperations` and `SQL_POSITION`).
- In the `SQLGetFunctions` bullet, change `64 supported ids (92 exported
  symbols, 30 of them wide forms...)` to `65 supported ids (93 exported symbols,
  30 of them wide forms...)` and note `SQL_API_SQLBULKOPERATIONS = 24` is
  always true (including the ODBC 3.x bitmap and ODBC 2.x `array[24]`).
- In the `SQLGetInfo` bullet, note the static CA1 mask adds `SQL_CA1_BULK_ADD`
  when effective bulk write holds, `SQL_CA1_BULK_UPDATE_BY_BOOKMARK |
  SQL_CA1_BULK_DELETE_BY_BOOKMARK` when effective bulk write and bookmarks
  hold, and `SQL_CA1_BULK_FETCH_BY_BOOKMARK` when effective bulk read and
  bookmarks hold (ADR 0040; no new multirow bit).

## Apply step 4 — `SQLSetEnvAttr`/`SQLGetEnvAttr` and `SQLParamData`/`SQLPutData` bullets

- In the `SQLSetEnvAttr` / `SQLGetEnvAttr` bullet, add the environment-wide
  phase gate: `SQLSetEnvAttr` returns `SQL_ERROR`/`HY010` on the environment
  handle while ANY live statement under ANY connection of the environment is
  in the streamed-output phase (`SQL_PARAM_DATA_AVAILABLE`) or in
  `SQL_NEED_DATA`. The gate runs after handle validation and diagnostic clear,
  before attribute/value validation and any request or state change, and
  applies to every attribute id (`SQL_ATTR_ODBC_VERSION`,
  `SQL_ATTR_OUTPUT_NTS`, `SQL_ATTR_CP_MATCH`, unknown); `SQLGetEnvAttr` stays
  allowed, and behavior returns after the phase ends.
- In the `SQLParamData` and `SQLPutData` bullet, add that column
  data-at-execution for `SQLBulkOperations` and `SQLSetPos` is implemented
  (returns `SQL_NEED_DATA`; `SQLParamData` reports the bound
  `TargetValuePtr` address row-major; `SQLPutData` supplies column chunks
  under the same rules; the final `SQLParamData` performs the bulk/setpos
  operation; `SQLCancel` ends the sequence) and add `SQLSetEnvAttr` to the
  list of entrypoints gated `HY010` while a statement is in `SQL_NEED_DATA`.
