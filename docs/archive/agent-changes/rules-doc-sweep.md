# Rule-file sweep — applyable before/after proposal

- Targets: `.claude/rules/odbc-behavior.md` and
  `.claude/rules/wire-protocol.md` (the two path-scoped rule files).
- Status: applied 2026-12-20 by the main session (`docs/rules-sweep`), with
  stale fragments reconciled against current code (streamed kinds bind, null
  indicators accepted, column-0 bookmark record describeable, `SQLNativeSql`
  normalizes).
- Scope: the slices named in the task evidence — SQLGetData/bound-fetch C
  targets, raw statement/connection attribute pass-through, close-cursor
  release, SQLMoreResults, SQLBindParameter output and data-at-execution,
  SQLNativeSql character lengths, bookmarks, SQLSetPos, the 01S02
  revert-on-close rule, and SQL_ODBC_VER without an open connection.
- Every claim below was checked against the merged host code
  (`sdk/src/odbc/**`), the wire schema (`proto/*.proto`), and the owning phase
  spec, not copied from the task goal. The current-facing
  `docs/odbc-support.md` rows are the cross-check; they already describe the
  merged behavior.

## How to apply

Apply each numbered edit by replacing the **Before** block with the **After**
block verbatim. Line numbers are those of the branch base
(`origin/main` at the fixture commit). Do not reflow or renumber the
surrounding bullets. Edits marked *no change* record a verified surface that
the slices did not move; do not edit them.

After applying, close the two narrowed `docs/deferred.md` entries (this
proposal already narrows them; the main session applies the rule text and
closes the entries). The separate
`docs/agent-changes/integrated-auth-wire-rule.md` proposal rewrites the
authentication-capability bullet in the same wire rule; this sweep deliberately
does **not** touch that bullet, and its field numbers must be corrected when it
is applied: `supports_integrated_auth` is field **9** (field 8 is
`supports_output_parameters`; fields 10 and 11 are `supports_bookmarks` and
`supports_set_pos`).

---

# `.claude/rules/odbc-behavior.md`

## 1. SQLBindCol — full C-target fetch matrix and column 0 ([lines 307–329])

Evidence: `sdk/src/odbc/convert/to_c.rs:61-97` converts every known C type
(`SQL_C_DEFAULT` resolves the column default), spec
`docs/test-specs/phase-2/sql-get-data-c-data-types.md:654-713`; bookmark bind
rules in `docs/test-specs/phase-9/sql-fetch-scroll.md:1328-1338` and
`docs/odbc-support.md:80`.

**Before** (the two sentences to replace; the rest of the bullet is
unchanged):

```markdown
  `TargetValuePtr` unbinds and succeeds even when the column was not bound;
  column 0 (bookmarks off) and a column past an executed or prepared result
  are `07009`;
  an unknown C target is `HY003`; a negative `BufferLength` is `HY090`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Before an execute
  the column check is deferred. Known-but-deferred C targets
  (`SQL_C_DEFAULT`/`BINARY`/`NUMERIC`/`GUID`/interval) bind successfully but
  their fetch conversion is `HYC00`. A failed bind leaves the earlier binding
```

**After**:

```markdown
  `TargetValuePtr` unbinds and succeeds even when the column was not bound;
  column 0 with bookmarks off and a column past an executed or prepared result
  are `07009`;
  an unknown C target is `HY003`; a negative `BufferLength` is `HY090`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Before an execute
  the column check is deferred. Every known C target binds successfully and
  converts on fetch with the same SQL-to-C matrix as `SQLGetData`:
  `SQL_C_DEFAULT` picks the column's default C type, and `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and the interval C types use the reference
  layouts. Column 0 is the bookmark column only with `SQL_ATTR_USE_BOOKMARKS`
  on: `SQL_C_VARBOOKMARK` (`SQL_C_BINARY`) in VARIABLE mode and
  `SQL_C_BOOKMARK` (`SQL_C_ULONG`) in FIXED mode; a mismatched target is
  `07006`, a VARIABLE buffer other than 8 bytes is `HY090`, and the fetch
  writes the row's 1-based snapshot position at the mode's width (a
  forward-only row has no bookmark: `SQL_NULL_DATA`). A failed bind leaves the
  earlier binding
```

## 2. SQLBindParameter — output/input-output kinds and write-back ([lines 330–350])

Evidence: `sdk/src/odbc/ffi/statement.rs:290,339,912` (capability gate),
`proto/statement.proto:45-65`, `proto/driver.proto:97,111,195`; spec
`docs/test-specs/phase-3/sql-bind-parameter.md:576-665`;
`docs/odbc-support.md:92`.

**Before** (replace the whole bullet):

```markdown
- `SQLBindParameter` is host-local APD state and sends nothing to the sidecar
  at bind time. A `ParameterNumber` below
  1 is `07009`. `SQL_PARAM_INPUT` is the only implemented kind:
  `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT`, and the ODBC 3.8 streamed kinds
  (the Windows SDK values are 1/2/4/8/16) are defined but unsupported
  (`HYC00`), and any other value is `HY105`. An unknown `ValueType` is `HY003`
  (known-but-deferred C targets such as `SQL_C_DEFAULT`/`BINARY`/`NUMERIC` bind
  successfully) and an invalid `ParameterType` is `HY004`; a null
  `StrLen_or_IndPtr` is `HY009`; a negative `BufferLength` is `HY090`; a
  `ColumnSize` that does not fit the descriptor's `SQLLEN`, or a negative
  `DecimalDigits`, is `HY104`. A null
  `ParameterValuePtr` is not an unbind: it is a NULL parameter when the
  indicator is `SQL_NULL_DATA` or a data-at-execution marker, and any other
  indicator is `HY009`. A successful bind replaces an earlier binding for that
  number, grows the APD `SQL_DESC_COUNT` to the highest bound number, and
  records the C and SQL types, kind, value/indicator pointers, buffer length,
  `ColumnSize`, and `DecimalDigits`; a failed bind leaves the earlier binding
  unchanged. Each `SQLExecDirect`/`SQLExecute` snapshots the bindings and sends
  them as `repeated Parameter { number, sql_type, value }`, converting the C
  value to the bound SQL type (ADR 0004); bindings persist across executes until
  `SQL_RESET_PARAMS` clears the APD (`SQL_UNBIND` resets the ARD instead).
```

**After**:

```markdown
- `SQLBindParameter` is host-local APD state and sends nothing to the sidecar
  at bind time. A `ParameterNumber` below
  1 is `07009`. `SQL_PARAM_INPUT` (1), `SQL_PARAM_INPUT_OUTPUT` (2), and
  `SQL_PARAM_OUTPUT` (4) are implemented; the ODBC 3.8 streamed kinds
  `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and `SQL_PARAM_OUTPUT_STREAM` (16) are
  defined but `HYC00`, and any other value is `HY105`. Input/output validates
  like input; output-only may pass a null `ParameterValuePtr` and
  `StrLen_or_IndPtr` together (the returned value is discarded), while the
  retained narrow deviation keeps a null value pointer with an ordinary
  indicator, and a null indicator with a non-null value, `HY009`. An unknown
  `ValueType` is `HY003` (known-but-deferred input C targets such as
  `SQL_C_DEFAULT`/`BINARY`/`NUMERIC` still bind successfully) and an invalid
  `ParameterType` is `HY004`; a null
  `StrLen_or_IndPtr` is `HY009` (except the output-only both-null case); a
  negative `BufferLength` is `HY090`; a
  `ColumnSize` that does not fit the descriptor's `SQLLEN`, or a negative
  `DecimalDigits`, is `HY104`. A null
  `ParameterValuePtr` is not an unbind: it is a NULL parameter when the
  indicator is `SQL_NULL_DATA` or a data-at-execution marker, and any other
  indicator is `HY009`. A successful bind replaces an earlier binding for that
  number, grows the APD `SQL_DESC_COUNT` to the highest bound number, and
  records the C and SQL types, kind, value/indicator pointers, buffer length,
  `ColumnSize`, and `DecimalDigits`; a failed bind leaves the earlier binding
  unchanged. Each `SQLExecDirect`/`SQLExecute` snapshots the bindings and sends
  them as `repeated Parameter { number, sql_type, value }` plus
  `input_output_type` (absent/`0` for input, `2` for input/output, `4` for
  output); an output-only parameter carries the direction and no value, and it
  does not take part in `?` substitution. Executing an output-capable binding
  against a sidecar that did not advertise
  `HelloResponse.supports_output_parameters` is `SQL_ERROR`/`HYC00` before any
  request. After a successful reply the host converts each
  `OperationResponse.output_parameters` record with the `SQLGetData` SQL-to-C
  matrix and writes it back to the bound buffer: a null cell or an absent
  record sets `SQL_NULL_DATA` and leaves the buffer untouched; a character
  target honors `BufferLength` and reports the untruncated converted byte
  length (`01004` on truncation); a fixed target writes its C size and reports
  it; conversion SQLSTATEs are `SQLGetData`'s. A failed reply writes no output
  value. Bindings persist across executes until `SQL_RESET_PARAMS` clears the
  APD (`SQL_UNBIND` resets the ARD instead).
```

## 3. SQLParamData/SQLPutData — new bullet ([insert after line 350])

Evidence: spec `docs/test-specs/phase-3/sql-param-data-put-data.md:221-255`;
`docs/odbc-support.md:93`; no new wire frame
(`proto/statement.proto:45-57` is unchanged).

**Before**: none (the entrypoints have no bullet).

**After** (insert one bullet immediately after edit 2's bullet, before the
`SQLSetStmtAttr` bullet):

```markdown
- `SQLParamData` and `SQLPutData` implement host-side data-at-execution input
  parameters. A bound input parameter whose indicator is `SQL_DATA_AT_EXEC`
  (-2) or `SQL_LEN_DATA_AT_EXEC(length)` (-100 - length) makes
  `SQLExecDirect`/`SQLExecute` return `SQL_NEED_DATA` (99) with no request.
  `SQLParamData` reports, in `ValuePtrPtr`, the bound `ParameterValuePtr` token
  for each data-at-execution parameter in ascending parameter-number order,
  and `SQLPutData` appends a chunk for the current parameter. Character C data
  may be chunked; a fixed-width C value is one chunk (`HY019` for a second).
  `SQL_NULL_DATA` supplies NULL (`HY020` for data after it),
  `SQL_DEFAULT_PARAM` is `07S01`, a negative length other than `SQL_NTS` or
  `SQL_NULL_DATA` is `HY090`, and a null `DataPtr` with a positive length is
  `HY009`. The call after the last chunk assembles every data-at-execution
  value into the existing `repeated Parameter` snapshot and executes once,
  returning the execute code (`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, the
  execution SQLSTATE, or `SQL_NO_DATA` for a zero-row searched DML).
  `SQLParamData` with no preceding `SQL_NEED_DATA` execute, and `SQLPutData`
  outside a `SQLParamData`/`SQLPutData` sequence, are `HY010`. Both are ANSI
  only; the reference defines no wide form.
```

## 4. SQLSetStmtAttr — host-owned KEYSET_SIZE, bookmarks, concurrency ([lines 351–394])

Evidence: `sdk/src/odbc/attributes.rs:534-557` (KEYSET replace/restore),
`:686-706` (bookmarks), `:352` and `docs/test-specs/phase-9/sqlsetpos.md:203-206`
(concurrency); `docs/odbc-support.md:146`.

**Before** (three fragments in the same bullet):

```markdown
  and bounds the statement's query requests; `SQL_ATTR_RETRIEVE_DATA` accepts
  `SQL_RD_OFF`/`SQL_RD_ON`; the cursor family follows ADR 0010 decision 2 (a
  static request the sidecar does not support, and a keyset/dynamic or
  non-read-only concurrency request, are substituted with
  `SQL_SUCCESS_WITH_INFO`/`01S02` and read back as forward-only and read-only,
  and a substituted cursor value is restored on cursor close);
```

```markdown
  row or past the end, it is `SQL_ERROR`/`24000`. Setting `SQL_ATTR_CONCURRENCY`,
  `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS`
  while a cursor is open is `24000`, and on a prepared statement is `HY011`,
  both before the value check (the last two are forwarded after that gate).
```

```markdown
  value applies to later result sets. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, bookmarks on and async on are `HYC00`, a
  positive `SQL_ATTR_KEYSET_SIZE` substitutes 0 with `01S02` and a negative one
  is `HY024`, `SQL_ATTR_AUTO_IPD`, `SQL_ATTR_METADATA_ID`,
  `SQL_ATTR_MAX_LENGTH`, `SQL_ATTR_SIMULATE_CURSOR`, and the
  parameter-array/bookmark-pointer group are `HYC00`, an out-of-set discrete
  value is `HY024`, and an unknown identifier is `HY092`.
```

**After**:

```markdown
  and bounds the statement's query requests; `SQL_ATTR_RETRIEVE_DATA` accepts
  `SQL_RD_OFF`/`SQL_RD_ON`; the cursor family follows ADR 0010 decisions 2 and
  13 (a static request the sidecar does not support, and a keyset/dynamic
  request, are substituted with `SQL_SUCCESS_WITH_INFO`/`01S02` and read back
  as forward-only or static; `SQL_CONCUR_LOCK` is accepted when the sidecar
  advertises `supports_set_pos`, a requested `SQL_CONCUR_VALUES`/`ROWVER`
  substitutes `SQL_CONCUR_LOCK` with `01S02` under that capability and
  `SQL_CONCUR_READ_ONLY` otherwise; a substituted cursor or concurrency value
  is restored on cursor close);
```

```markdown
  row or past the end, it is `SQL_ERROR`/`24000`. Setting `SQL_ATTR_CONCURRENCY`,
  `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS`
  while a cursor is open is `24000`, and on a prepared statement is `HY011`,
  both before the value check (only `SQL_ATTR_SIMULATE_CURSOR` is forwarded
  after that gate).
```

```markdown
  value applies to later result sets. `SQL_ATTR_KEYSET_SIZE` is host-owned: a
  positive request stores the application value, substitutes the effective
  value with 0 and warns `01S02` (the open cursor keeps the substitute and the
  request is restored when the cursor closes), a negative value is `HY024`,
  and 0 is accepted. `SQL_ATTR_USE_BOOKMARKS` accepts `SQL_UB_OFF`,
  `SQL_UB_ON`/`SQL_UB_FIXED`, and `SQL_UB_VARIABLE`; a non-OFF mode without
  the sidecar's `supports_bookmarks` is `HYC00`, and any other value is
  `HY024`. `SQL_ATTR_FETCH_BOOKMARK_PTR` stores the application's bookmark-cell
  address. The sidecar owns the forwarded policy:
  `SQL_ATTR_NOSCAN` stores off/on, async on is `HYC00`, `SQL_ATTR_AUTO_IPD`,
  `SQL_ATTR_METADATA_ID`, `SQL_ATTR_MAX_LENGTH`,
  `SQL_ATTR_SIMULATE_CURSOR`, and the parameter-array group are `HYC00`, an
  out-of-set discrete value is `HY024`, and an unknown identifier is `HY092`.
```

## 5. SQLDescribeCol / SQLColAttribute — column 0 is the deferred bookmark record

Evidence: spec `docs/test-specs/phase-9/sql-fetch-scroll.md:1336-1338`.

**Before** (`SQLDescribeCol`, lines 249–250):

```markdown
  `07005` (checked before the column index); column 0
  (bookmarks off) and a number past the result columns are `07009`;
```

**After**:

```markdown
  `07005` (checked before the column index); column 0 (the bookmark
  descriptor record, deferred) and a number past the result columns are
  `07009`;
```

**Before** (`SQLColAttribute`, lines 266–268):

```markdown
  so its fields are available again. Column 0 (bookmarks off) and a number past
  the result columns are
  `07009`;
```

**After**:

```markdown
  so its fields are available again. Column 0 (the bookmark descriptor
  record, deferred) and a number past the result columns are
  `07009`;
```

## 6. SQLFetchScroll — supported bookmark orientation ([lines 212–220])

Evidence: `docs/odbc-support.md:77`; spec
`docs/test-specs/phase-9/sql-fetch-scroll.md:1328-1338,1583-1600`.

**Before** (one fragment):

```markdown
- `SQLFetchScroll` positions and fetches a rowset over the static snapshot or
  the forward-only buffer. `SQL_FETCH_NEXT` is always available; `FIRST`,
  `LAST`, `PRIOR`, `ABSOLUTE`, and `RELATIVE` require the sidecar's static
  cursor. An invalid orientation, a non-NEXT orientation on a forward-only or
  non-scrollable cursor, `SQL_FETCH_BOOKMARK` with bookmarks off, and
  `SQL_FETCH_RESUME` are `HY106`;
```

**After**:

```markdown
- `SQLFetchScroll` positions and fetches a rowset over the static snapshot or
  the forward-only buffer. `SQL_FETCH_NEXT` is always available; `FIRST`,
  `LAST`, `PRIOR`, `ABSOLUTE`, and `RELATIVE` require the sidecar's static
  cursor. `SQL_FETCH_BOOKMARK` is supported on a static cursor with
  `SQL_ATTR_USE_BOOKMARKS` on and starts the rowset at the bookmark read from
  `SQL_ATTR_FETCH_BOOKMARK_PTR` plus the call's offset; a null pointer, a zero
  bookmark, or one outside the snapshot is `HY111`, while bookmarks off, or a
  forward-only/non-scrollable cursor, is `HY106`. An invalid orientation,
  `SQL_FETCH_RESUME`, and any other non-NEXT orientation on a forward-only or
  non-scrollable cursor are `HY106`;
```

## 7. SQLExtendedFetch — fixed bookmark by value ([lines 221–228])

Evidence: `docs/odbc-support.md:79`; spec
`docs/test-specs/phase-9/sql-fetch-scroll.md:1328-1338`.

**Before** (one fragment):

```markdown
  untouched. `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored. A per-row warning is
```

**After**:

```markdown
  untouched. `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored. `SQL_FETCH_BOOKMARK`
  takes `FetchOffset` itself as the 4-byte fixed bookmark and ignores
  `SQL_ATTR_FETCH_BOOKMARK_PTR`; a zero or out-of-range bookmark is `HY111`.
  A per-row warning is
```

## 8. SQLSetPos — new bullet ([insert after line 228])

Evidence: spec `docs/test-specs/phase-9/sqlsetpos.md:178-221`;
`docs/odbc-support.md:78`; `proto/driver.proto:67-70`,
`proto/statement.proto:102-129`; `sdk/src/odbc/ffi/statement.rs:197`.

**Before**: none.

**After** (insert immediately after the `SQLExtendedFetch` bullet):

```markdown
- `SQLSetPos` is ANSI only (the reference defines no wide form) and operates
  on the open static snapshot: `SQL_POSITION` is host-local, while
  `SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` send
  `SetPosRequest { connection_id, statement_id, row_number (1-based absolute
  row), operation, lock_type, repeated SetPosValue { column, value } }` only
  when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never crosses
  the wire. It is exported and reported by `SQLGetFunctions` regardless of the
  capability. Validation order: an unexecuted statement or no open cursor is
  `HY010`; an unknown `Operation`/`LockType` is `HY092`; `SQL_ADD` and
  `SQL_LOCK_EXCLUSIVE`/`SQL_LOCK_UNLOCK` are `HYC00`; no positioned rowset is
  `24000`; a forward-only cursor is `HY109`; `RowNumber` 0 with `SQL_POSITION`
  is `HY109` and with the other operations is `HYC00`; `RowNumber` past the
  rowset is `HY107`; a deleted or not-fetched target row is `HY109` and the
  element becomes `SQL_ROW_ERROR`; UPDATE/DELETE at the effective
  `SQL_CONCUR_READ_ONLY` is `HY092`; and REFRESH/UPDATE/DELETE without the
  capability is `HYC00`. An UPDATE cell follows the reference: `SQL_NULL_DATA`
  sends a null cell, `SQL_COLUMN_IGNORE` omits the column, a
  data-at-execution length is `HYC00`, an invalid negative length or a null
  data pointer with a nonzero length is `HY090`, and no updatable column is
  `21S02`. The status array is updated (`POSITION` unchanged; `REFRESH`
  `SQL_ROW_SUCCESS`; `UPDATE` `SQL_ROW_UPDATED`; `DELETE` `SQL_ROW_DELETED`;
  failure `SQL_ROW_ERROR`); a REFRESH reply installs its one-row `Page`, and
  UPDATE/DELETE reply `affected_rows = 1`. A sidecar rejection is mapped
  through the reply, an unexpected reply is `HY000`, and a transport failure is
  `08S01` with the sidecar shut down.
```

## 9. Bookmarks — new consolidated bullet ([insert after edit 8])

Evidence: spec `docs/test-specs/phase-9/sql-fetch-scroll.md:1328-1338,1583-1680`;
`proto/statement.proto:96-99`, `proto/row.proto:54-55`;
`sdk/src/odbc/attributes.rs:686-706`; `docs/odbc-support.md:80,109`.

**Before**: none.

**After** (insert immediately after the `SQLSetPos` bullet):

```markdown
- Bookmarks are supported on a static (scrollable) cursor only, gated by the
  sidecar's `supports_bookmarks` hello bit (with `supports_static_cursor`;
  ADR 0010 decision 12). A bookmark is the row's 1-based position in the
  static snapshot; the variable form is 8 bytes little-endian and the fixed
  form the low 4 bytes, and both are driver-defined protocol values.
  `SQL_ATTR_USE_BOOKMARKS` and `SQL_ATTR_FETCH_BOOKMARK_PTR` are host-owned;
  column 0 is bindable and readable only with bookmarks on
  (`SQL_C_VARBOOKMARK`/`SQL_C_BINARY` in VARIABLE mode,
  `SQL_C_BOOKMARK`/`SQL_C_ULONG` in FIXED mode), and the column-0 descriptor
  record (`SQLDescribeCol(0)`/`SQLColAttribute(0)`) stays `07009` and deferred
  (decision 10). `SQLGetInfo` adds the bookmark bits (see the `SQLGetInfo`
  bullet), and a bookmark is valid only while the snapshot cursor is open
  (`SQL_BOOKMARK_PERSISTENCE` 0). `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` end the snapshot; a later fetch is `HY010` (no
  open cursor) before any bookmark read.
```

## 10. SQLGetData — full C-target matrix, binary part reads, column 0 ([lines 598–630])

Evidence: `sdk/src/odbc/convert/to_c.rs:61-97,368-372`; spec
`docs/test-specs/phase-2/sql-get-data-c-data-types.md:654-713`;
`docs/odbc-support.md:81`.

**Before** (two fragments and one sentence in the same bullet):

```markdown
  fetched, or the cursor ran past the end) is `24000`; a column outside
  `1..=result.columns.len()` is `07009`. The ANSI entrypoint supports the C
  targets in `docs/test-specs/phase-2/sql-get-data-c-data-types.md`:
  `SQL_C_CHAR`, `SQL_C_WCHAR`, the integer family (`STINYINT` through
  `UBIGINT`), `SQL_C_FLOAT`, `SQL_C_DOUBLE`, `SQL_C_BIT`, and
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`. Fixed targets ignore `BufferLength`,
```

**After**:

```markdown
  fetched, or the cursor ran past the end) is `24000`; column 0 is the
  bookmark column only with bookmarks on (a non-bookmark target is `HY003`;
  `07009` with bookmarks off), and any other column outside
  `1..=result.columns.len()` is `07009`. The ANSI entrypoint supports the full
  SQL-to-C matrix in
  `docs/test-specs/phase-2/sql-get-data-c-data-types.md`: `SQL_C_DEFAULT`,
  `SQL_C_CHAR`/`SQL_C_WCHAR`, the integer family (`STINYINT` through
  `UBIGINT`), `SQL_C_FLOAT`/`SQL_C_DOUBLE`, `SQL_C_BIT`,
  `SQL_C_TYPE_DATE`/`TIME`/`TIMESTAMP`, `SQL_C_NUMERIC`
  (`SQL_NUMERIC_STRUCT`), `SQL_C_BINARY`, `SQL_C_GUID` (`SQLGUID`), and every
  `SQL_C_INTERVAL_*` (`SQL_INTERVAL_STRUCT`), including
  character-to-numeric/temporal parsing and binary/GUID-to-character
  rendering. Fixed targets ignore `BufferLength`,
```

**Before** (the deferred-target sentence):

```markdown
  `HY003`; a known but deferred target (`SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, the interval C types) is `HYC00`; an
  implemented target with no conversion for the source family is `07006`;
```

**After**:

```markdown
  `HY003`; `SQL_C_DEFAULT` on a column whose SQL type has no default C type is
  `HYC00`; a defined target with no conversion for the source family is
  `07006`;
```

**Before** (the part-read sentence):

```markdown
  is `HY009`. Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character part reads continue, and
```

**After**:

```markdown
  is `HY009`. Read state is keyed by `(column, target type)`: fixed targets are
  consumed after one successful read, character and binary part reads
  continue, and
```

## 11. SQLGetInfo — SQL_ODBC_VER without a connection and bookmark/set-pos bits ([lines 449–489])

Evidence: `sdk/src/odbc/info.rs:275-279,401`,
`sdk/src/odbc/ffi/connection.rs:475-480`; spec
`docs/test-specs/phase-4/sql-get-info.md:553-564,674-687,709-716`;
`docs/odbc-support.md:109`; bookmark/set-pos masks in
`docs/test-specs/phase-9/sql-fetch-scroll.md:1540-1552` and
`docs/test-specs/phase-9/sqlsetpos.md:248-255`.

**Before** (the host-local list, the cursor-value list, and the
connection-state sentence):

```markdown
- `SQLGetInfo` is connection-scoped. `SQL_DRIVER_NAME` (`"flex_odbc.dll"`),
  `SQL_DRIVER_VER` (the crate version in `##.##.####` form),
  `SQL_DRIVER_ODBC_VER` (`"03.50"`), `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`,
  `SQLUINTEGER` 3) are host-local; `SQL_DBMS_NAME` and `SQL_DBMS_VER` are
  forwarded to the sidecar through the `get_info` request. The ADR 0010 §8
  cursor values are host-local but connection-scoped because they depend on
  the sidecar's `supports_static_cursor` bit: `SQL_SCROLL_OPTIONS`,
  `SQL_SCROLL_CONCURRENCY`, `SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`,
  `SQL_ROW_UPDATES`, the forward-only and static cursor attribute pairs, the
  keyset/dynamic attribute pairs, and
  `SQL_CURSOR_COMMIT_BEHAVIOR`/`SQL_CURSOR_ROLLBACK_BEHAVIOR`
  (`SQL_CB_PRESERVE`). Every other ODBC 3.5-defined InfoType returns the
  reference default at its named width; ODBC-reserved-undefined values
  (0-999 and 10000-19999) are `HY096`, and an unsupported driver-specific
  value is `HYC00`. An open
  connection is required for sidecar-forwarded and cursor values (`08003`
  before connect or after disconnect; a stale token is `SQL_INVALID_HANDLE`);
  host-owned values are available on an
  allocated-but-never-connected DBC because the Windows DM probes
  `SQL_DRIVER_ODBC_VER` before connect to classify the driver as ODBC 3.x, and
  are `08003` after a later disconnect.
```

**After**:

```markdown
- `SQLGetInfo` is connection-scoped. `SQL_DRIVER_NAME` (`"flex_odbc.dll"`),
  `SQL_DRIVER_VER` (the crate version in `##.##.####` form),
  `SQL_DRIVER_ODBC_VER` (`"03.50"`), `SQL_MAX_CONCURRENT_ACTIVITIES` and its
  ODBC 2.0 alias `SQL_ACTIVE_STATEMENTS` (both InfoType 1, `SQLUSMALLINT` 1),
  `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER`,
  `SQLUINTEGER` 3), and `SQL_ODBC_VER` (InfoType 10, the reference default
  empty text with `StringLengthPtr` 0 and no diagnostic) are host-local;
  `SQL_DBMS_NAME` and `SQL_DBMS_VER` are
  forwarded to the sidecar through the `get_info` request. The ADR 0010 §8
  cursor values are host-local but connection-scoped because they depend on
  the sidecar's capability bits: `SQL_SCROLL_OPTIONS`,
  `SQL_SCROLL_CONCURRENCY`, `SQL_FETCH_DIRECTION`, `SQL_STATIC_SENSITIVITY`,
  `SQL_ROW_UPDATES`, the forward-only and static cursor attribute pairs, the
  keyset/dynamic attribute pairs, and
  `SQL_CURSOR_COMMIT_BEHAVIOR`/`SQL_CURSOR_ROLLBACK_BEHAVIOR`
  (`SQL_CB_PRESERVE`). With `supports_bookmarks`, `SQL_FETCH_DIRECTION` adds
  `SQL_FD_FETCH_BOOKMARK` (0x80), `SQL_STATIC_CURSOR_ATTRIBUTES1` adds
  `SQL_CA1_BOOKMARK`, and `SQL_BOOKMARK_PERSISTENCE` is 0; with
  `supports_set_pos`, `SQL_SCROLL_CONCURRENCY` adds `SQL_SCCO_LOCK`,
  `SQL_STATIC_CURSOR_ATTRIBUTES1` adds
  `SQL_CA1_POS_POSITION`/`_POS_UPDATE`/`_POS_DELETE`/`_POS_REFRESH`/
  `_LOCK_NO_CHANGE`, and `SQL_STATIC_CURSOR_ATTRIBUTES2` adds
  `SQL_CA2_LOCK_CONCURRENCY`. Every other ODBC 3.5-defined InfoType returns
  the reference default at its named width; ODBC-reserved-undefined values
  (0-999 and 10000-19999) are `HY096`, and an unsupported driver-specific
  value is `HYC00`. An open
  connection is required for sidecar-forwarded and cursor values (`08003`
  before connect or after disconnect; a stale token is `SQL_INVALID_HANDLE`).
  `SQL_ODBC_VER` alone is answerable without an open connection, before
  connect and after a later disconnect; the other host-owned values are
  available only on an allocated-but-never-connected DBC because the Windows
  DM probes `SQL_DRIVER_ODBC_VER` before connect to classify the driver as
  ODBC 3.x, and are `08003` after a later disconnect.
```

## 12. SQLGetFunctions — current surface counts ([lines 490–493])

Evidence: `sdk/src/odbc/functions.rs` (64 `true` rows);
`sdk/abi-tests/exported-symbols.txt` (92 symbols); the wide list in this rule
(30 wide entrypoints); `docs/odbc-support.md:4`.

**Before**:

```markdown
  ids; the supported column is 61 supported ids (89 exported symbols, 30 of
  them wide forms that share ids with their ANSI forms), including the Driver
```

**After**:

```markdown
  ids; the supported column is 64 supported ids (92 exported symbols, 30 of
  them wide forms that share ids with their ANSI forms), including the Driver
```

## 13. SQLNativeSql — new bullet ([insert before the `SQLEndTran` bullet, line 631])

Evidence: spec `docs/test-specs/phase-5/sql-native-sql.md:77-116,118-161`
and `docs/test-specs/phase-5/sql-native-sql-w.md:158-190`;
`docs/odbc-support.md:129`.

**Before**: none.

**After** (insert immediately before the `SQLEndTran` bullet):

```markdown
- `SQLNativeSql` and `SQLNativeSqlW` are host-local passthroughs: the input
  text is returned unchanged because the driver has no parser or dialect
  contract, and an open connection is required (`08003` before connect or
  after disconnect; a null or stale connection is `SQL_INVALID_HANDLE`). ANSI
  `TextLength1`, `BufferLength`, and `TextLength2Ptr` count bytes in the active
  code page (the reference's ANSI count-of-characters): a null
  `InStatementText` is `HY009`, a negative `TextLength1` other than `SQL_NTS`
  is `HY090`, and an explicit `TextLength1` selects that prefix. A negative
  `BufferLength` is `HY090` only with a non-null `OutStatementText`;
  truncation keeps `BufferLength - 1` bytes plus a NUL, warns `01004`, and
  `TextLength2Ptr` is the untruncated byte count, reported even for a null
  `OutStatementText` or a zero `BufferLength`. The wide form counts
  `SQLWCHAR` (16-bit) units and truncates at a unit boundary, so it can split
  a surrogate pair; `TextLength2Ptr` is a unit count.
```

## 14. Verified no-change surfaces

- **Raw statement/connection attribute pass-through** — already stated in the
  `SQLSetStmtAttr`/`SQLGetStmtAttr` and `SQLSetConnectAttr`/`SQLGetConnectAttr`
  bullets (raw `SQL_ATTR_*` id/value, sidecar-owned policy, ADR 0012). Edits 4
  only move the now host-owned bookmark and key-set rows; the pass-through
  policy sentence is unchanged.
- **Close-cursor release** — the `SQLFreeStmt` and `SQLCloseCursor` bullets
  already send `free_cursor` with an open cursor, keep the buffered cursor on
  a sidecar error, and map transport failure/deadline. No change.
- **SQLMoreResults** — the bullet already carries the batch contract, the
  host-local no-request states, the zero-row searched-DML `SQL_NO_DATA`
  deviation, and the `free_cursor` discard. No change.
- **01S02 revert-on-close** — the cursor and key-set substitutes are already
  stated as restored on cursor close in the `SQLSetStmtAttr` bullet (edit 4
  keeps that, and adds the `supports_set_pos` concurrency case).
- **Wide entrypoints** — none of this sweep's slices adds a wide form:
  `SQLSetPos`, `SQLParamData`, `SQLPutData`, `SQLMoreResults`,
  `SQLFetchScroll`, `SQLExtendedFetch`, and the bookmark surface are ANSI only,
  and `SQLGetTypeInfoW`/`SQLColumnsW`/`SQLNativeSqlW` are already in the
  30-wide list. The list and the "thirty wide entrypoints" sentence are
  unchanged.

---

# `.claude/rules/wire-protocol.md`

## 15. Envelope — `set_pos = 42` and the host-sends prose ([lines 25–40])

Evidence: `proto/driver.proto:55-71`; spec
`docs/test-specs/phase-9/sqlsetpos.md:215-221`.

**Before**:

```markdown
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, and `more_results`.
```

**After**:

```markdown
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the capability-gated `set_pos = 42`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, `more_results`, and
  `set_pos` (only when the sidecar advertised `supports_set_pos`;
  `SQL_POSITION` and catalog bookmarks never cross the wire).
```

## 16. Parameters — direction, output write-back, data-at-execution ([lines 51–58])

Evidence: `proto/statement.proto:45-65`, `proto/driver.proto:97,111,195`;
spec `docs/test-specs/phase-3/sql-bind-parameter.md:583-635` and
`docs/test-specs/phase-3/sql-param-data-put-data.md:228-233`.

**Before**:

```markdown
  answers `HYC00`. `ExecDirectRequest.parameters` and
  `ExecuteRequest.parameters` carry the current APD bindings as
  `repeated Parameter { number, sql_type, value }`: `number` is the 1-based
  `SQLBindParameter` number, `sql_type` the application's `ParameterType`, and
  `value` a `Cell` whose variant must belong to that SQL type's family
  (ADR 0004). The host snapshots the APD at execution and omits unbound
  numbers; a sidecar that counts markers may reject a count mismatch with
  `07002`.
```

**After**:

```markdown
  answers `HYC00`. `ExecDirectRequest.parameters` and
  `ExecuteRequest.parameters` carry the current APD bindings as
  `repeated Parameter { number, sql_type, value, input_output_type }`:
  `number` is the 1-based `SQLBindParameter` number, `sql_type` the
  application's `ParameterType`, and `value` a `Cell` whose variant must belong
  to that SQL type's family (ADR 0004). `input_output_type` is the ODBC
  InputOutputType: absent/`0` is `SQL_PARAM_INPUT`, `2` is
  `SQL_PARAM_INPUT_OUTPUT`, and `4` is `SQL_PARAM_OUTPUT`; an output-only
  parameter carries the direction and no value, and it does not take part in
  `?` substitution. Data-at-execution adds no frame: the host assembles the
  chunks from `SQLParamData`/`SQLPutData` and sends the assembled value in the
  same list when the final `SQLParamData` executes. The host snapshots the APD
  at execution and omits unbound numbers; a sidecar that counts markers may
  reject a count mismatch with `07002`.
```

## 17. Output parameters and capability bits — new bullet ([insert after line 89])

Evidence: `proto/driver.proto:97-100,111-114,195`,
`proto/statement.proto:59-65`; spec
`docs/test-specs/phase-3/sql-bind-parameter.md:583-635`; bookmark/set-pos
capabilities in `proto/driver.proto:99-100,113-114`.

**Before**: none.

**After** (insert immediately after the envelope bullet, after line 89 and
before the authentication bullet at line 90):

```markdown
- Output parameters, bookmarks, and positioned updates are additive
  capabilities, negotiated in `HelloRequest`/`HelloResponse` without a
  protocol-version bump: `supports_output_parameters = 8`,
  `supports_bookmarks = 10`, and `supports_set_pos = 11`. A sidecar that
  advertises `supports_output_parameters` returns
  `OperationResponse.output_parameters = 11` as
  `repeated OutputParameter { number, value }` after a successful execute
  (absent records mean no returned value); an output-capable binding against a
  sidecar that did not advertise it is `HYC00` before any request.
  `supports_bookmarks` (with `supports_static_cursor`) enables bookmark fetches
  and reads of `Row.bookmark`; `supports_set_pos` enables `SetPosRequest`
  (below). A sidecar that advertises none of them never receives the
  direction-bearing parameter, a bookmark fetch, or a set-pos call.
```

## 18. Scroll and bookmark fields ([lines 109–112])

Evidence: `proto/statement.proto:90-100`, `proto/row.proto:54-55`;
spec `docs/test-specs/phase-9/sql-fetch-scroll.md:1328-1338`.

**Before**:

```markdown
- Scrollable cursors are additive: `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`, and
  `Page` carries `first_row`/`row_count`. The host asks for a static snapshot
  only when the sidecar advertised `supports_static_cursor`.
```

**After**:

```markdown
- Scrollable cursors are additive: `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`,
  `bookmark` (the 1-based `SQL_FETCH_BOOKMARK` row; 0 means not a bookmark
  fetch), and `bookmark_offset` (the sidecar positions at
  `bookmark + bookmark_offset`), `Page` carries `first_row`/`row_count`, and
  `Row` carries `bookmark` (the row's 1-based snapshot position; 0 means no
  bookmark). The host asks for a static snapshot only when the sidecar
  advertised `supports_static_cursor`; a bookmark fetch or read additionally
  requires `supports_bookmarks`.
```

## 19. Positioned updates — new bullet ([insert after edit 18])

Evidence: `proto/driver.proto:67-70`, `proto/statement.proto:102-129`;
spec `docs/test-specs/phase-9/sqlsetpos.md:215-221`.

**Before**: none.

**After** (insert immediately after the scroll/bookmark bullet):

```markdown
- Positioned updates are capability-gated: `Request.set_pos = 42` carries
  `SetPosRequest { connection_id, statement_id, row_number (1-based absolute
  row), operation, lock_type, repeated SetPosValue { column, value } }` and is
  sent only when the sidecar advertised `supports_set_pos`; `SQL_POSITION`
  never crosses the wire. The reply is an `OperationResponse`: a REFRESH
  carries a one-row `Page`, UPDATE and DELETE carry `affected_rows = 1`, and
  the sidecar mutates its static snapshot in place (a deleted row is
  tombstoned so a later REFRESH of it is `HY109`).
```

## 20. Verified no-change wire surfaces

- **`free_cursor = 40` and `more_results = 41`** are already in the envelope
  list and host-sends prose, with their request/reply contracts.
- **Attribute pass-through (`set_attribute`/`get_attribute`)** already carries
  the raw id and the integer/text/null value and the sidecar-owned policy
  (ADR 0012) in the envelope paragraph.
- **No new frame** for `SQLParamData`/`SQLPutData`; edit 16 states that.

---

# Counts

- Supported `SQLGetFunctions` ids: **64** (edit 12).
- Exported symbols: **92** (`sdk/abi-tests/exported-symbols.txt`, symbols
  only); wide forms: **30** (unchanged; no new wide entrypoint).
- The wide-entrypoint list and its "thirty wide entrypoints" sentence are
  unchanged.

# Apply checklist (main session)

1. Apply edits 1–19 to `.claude/rules/odbc-behavior.md` and
   `.claude/rules/wire-protocol.md` verbatim; leave the *no change* bullets
   alone.
2. Apply or reconcile `docs/agent-changes/integrated-auth-wire-rule.md` in the
   same change. That proposal rewrites the authentication-capability bullet
   this sweep leaves untouched, and its capability field numbers need
   correction (`supports_integrated_auth` is field **9**; 8 is
   `supports_output_parameters`, 10 is `supports_bookmarks`, 11 is
   `supports_set_pos`).
3. Close the two `docs/deferred.md` entries narrowed by this task (the
   2026-12-12 output-parameters/wire entry and the 2026-12-12
   data-at-execution/`HYC00` entry).
4. Correct the stale `docs/architecture/doc-code-audit.md:99` row
   ("Data-at-execution and output parameters deferred") in the same change,
   as the output-parameters deferred entry requires.
