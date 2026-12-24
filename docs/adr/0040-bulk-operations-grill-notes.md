# ADR 0040 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-22. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:
- reference — verified the ADR's ODBC 3.5 claims and numeric constants against
  the Microsoft reference and the SQL Server baseline capture.
- code-impact — checked the ADR against the host, mock, proto, sample, and
  guard-test code.
- adversarial — attacked the ADR's internal consistency,
  capability/concurrency interaction, bounds, and lifecycle rules.

One counter-round; the architect resolved every challenge. The original grill
numbers the challenges G1–G33 across the three lenses (code-impact G1–G8,
reference G1–G11, adversarial G1–G14); G34 records the 2026-12-24
implementation amendment.

## Outcome

34 challenges: 34 resolved, 0 partial, 0 open (G34 records the 2026-12-24
implementation amendment).

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | code-impact | Shipped state says C# and Java implement set_pos; C# advertises SupportsSetPos but returns HYC00. | resolved — corrected the context; only Java implements set_pos; C# advertises but returns HYC00; the C# follow-up closes it. | Context (Shipped state); decision 6 |
| G2 | code-impact | SQL_ADD/UPDATE_BY_BOOKMARK reuse collect_update_values, which rejects column 0 with 07009 and returns 21S02 on empty values. | resolved — added a bulk value collector that skips column 0, rejects column > result columns with 07009, and does not return 21S02 for SQL_ADD. | Decision 3 (Value collection, 21S02) |
| G3 | code-impact | ffi_hot_path has no operation list; NAMED_FUNCTIONS is Rust function names. | resolved — dropped ffi_hot_path from the operation-list update; NAMED_FUNCTIONS only gains a new long function's Rust name. | Decision 6 |
| G4 | code-impact | C#/Java need the GovernedOperation Bulk -> bulk mapping and guard-test count bumps, not a routing arm. | resolved — stated the GovernedOperation/governedOperation mapping, buildContext ids, fields.len() 36->37, GOVERNED 25->26; RequestRouter default arms already exist. | Decision 6 |
| G5 | code-impact | Guard tests pin SQL_ATTR_ROW_OPERATION_PTR HYC00 and CursorCapabilities' three fields. | resolved — effective bulk capability is computed from SidecarCapabilities (no CursorCapabilities field); statement_attributes.rs assertion becomes a host-owned round-trip test. | Decisions 1, 5, 6 |
| G6 | code-impact | ADR does not say whether SQL_API_SQLBULKOPERATIONS joins SIDECAR_BACKED. | resolved — added to SIDECAR_BACKED like SQL_API_SQLSETPOS; SIDECAR_BACKED is classification, not a capability gate; SQLGetFunctions stays true. | Decision 1 |
| G7 | code-impact | Existing SQLSetPos cursor-shape checks precede RowNumber=0 HYC00. | resolved — stated the validation order (forward-only HY109, no positioned rowset 24000, then capability); HYC00 is existing behavior only for a positioned static cursor. | Decision 4 |
| G8 | code-impact | Removing SQL_ATTR_ROW_OPERATION_PTR from the mock HYC00 arm falls through to HY092. | resolved — the mock drops the id from the HYC00 arm; the host never forwards it, so no explicit mock arm is needed. | Decision 5 |
| G9 | reference | Wrong SQL_CA1_BULK_* values (0x4000/0x8000/0x10000/0x20000); standard values are 0x10000/0x20000/0x40000/0x80000; pre-existing SQL_CA1_POS_* constants are non-standard. | resolved — corrected the bulk bits to 0x10000/0x20000/0x40000/0x80000 (baseline 0x8124F confirms 0x80000); pre-existing SQL_CA1_POS_*/LOCK_NO_CHANGE and CRC constants recorded as DEF-2026-12-22-sqlgetinfo-ca1-bit-values. | Decision 1; decision 8; Related |
| G10 | reference | Return-code rule omits the 01xxx exception. | resolved — any 01xxx warning returns SQL_SUCCESS_WITH_INFO regardless of row count; the one-or-more-but-not-all rule applies only to non-01xxx errors. | Context; decisions 3, 4 |
| G11 | reference | Per-row HY109 for SQL_ROW_DELETED contradicts SQL_REFRESH's rule. | resolved — scoped HY109 to UPDATE_ROWS/DELETE_ROWS; REFRESH_ROWS leaves SQL_ROW_DELETED as SQL_ROW_DELETED and skips SQL_ROW_NOROW. | Decision 4 |
| G12 | reference | SQLSetPos(SQL_ADD) ignores RowNumber; the reference example uses RowNumber 11 with rowset size 10. | resolved — honors RowNumber: 0 inserts all N; n inserts element n, allowing n = rowset_size + 1; n > rowset_size + 1 is HY107. | Decision 3 (SQLSetPos(SQL_ADD) alias) |
| G13 | reference | SQL_ADD bookmark write-back is conditioned on SQL_UB_VARIABLE, not fixed mode. | resolved — write-back only with SQL_UB_VARIABLE; fixed mode does not write back (driver-defined); cites the column-0 BufferLength 8 HY090 rule. | Context; decision 3 |
| G14 | reference | SQLGetFunctions true regardless of capability is not a reference requirement. | resolved — reworded as a driver-defined choice consistent with SQLSetPos; cites the SQLGetFunctions SQL_TRUE/SQL_FALSE rule. | Decision 1 |
| G15 | reference | Data-at-execution columns require SQL_NEED_DATA in the reference. | resolved — recorded as a documented deviation DEF-2026-12-22-bulk-data-at-execution-need-data; HYC00 stays at value collection. | Decision 8 |
| G16 | reference | Develop-app page contradicts the function page on SQL_ADD before SQLFetch/SQLFetchScroll. | resolved — cites the function page and the Block Cursors/Scrollable Cursors/Backward Compatibility page; notes the develop-app contradiction. | Context (Reference semantics) |
| G17 | reference | Numeric constants lack an SDK header citation. | resolved — cites um/sqlext.h and lists the values. | Related; Context |
| G18 | reference | SQLSetStmtAttr's null-pointer sentence contradicts SQLSetPos's all-rows-proceed rule. | resolved — cites the SQLSetPos rule and notes the SQLSetStmtAttr inconsistency. | Context; decision 4 |
| G19 | reference | SQLSetPos(SQL_ADD) routed before cursor checks bypasses bulk_position_undefined HY109. | resolved — the bulk_position_undefined check runs first, so SQLSetPos(SQL_ADD) after SQLBulkOperations is HY109. | Decision 3 |
| G20 | adversarial | Bulk capability without supports_set_pos advertises write bits while writes return HY092 at READ_ONLY. | resolved — bulk writes and their SQL_CA1_BULK_* bits require supports_set_pos; SQL_FETCH_BY_BOOKMARK stays independent. | Decision 1 |
| G21 | adversarial | Per-row HY109 for SQL_ROW_DELETED contradicts SQL_REFRESH. | resolved — same as G11: HY109 scoped to UPDATE_ROWS/DELETE_ROWS; REFRESH_ROWS leaves deleted rows SQL_ROW_DELETED. | Decision 4 |
| G22 | adversarial | Return-code rule omits the 01xxx exception. | resolved — same as G10: 01xxx warnings always SQL_SUCCESS_WITH_INFO; non-01xxx errors use the one-or-more-but-not-all rule. | Context; decisions 3, 4 |
| G23 | adversarial | Decision 4 contradicts itself on the row operation array and rows-fetched for REFRESH_ROWS. | resolved — REFRESH_ROWS ignores the array and targets all N; the array is read only for UPDATE_ROWS/DELETE_ROWS; rows-fetched defined per operation. | Decision 4 |
| G24 | adversarial | bulk_position_undefined set/clear points omit close, re-execute, SQLPrepare, the alias, and all-fail SQL_ERROR. | resolved — set after any wire-reaching SQLBulkOperations (including all-fail SQL_ERROR), not on pre-request validation failure; cleared by fetch, close, execute, SQLPrepare; SQLSetPos(SQL_ADD) sets it. | Decision 3 |
| G25 | adversarial | Post-bulk NEXT/PRIOR/RELATIVE behavior is unpinned. | resolved — the host leaves the position unchanged; NEXT/PRIOR/RELATIVE continue from it; FIRST/LAST/ABSOLUTE/BOOKMARK reposition; cursor-reaching fetches clear the flag. | Decision 3 |
| G26 | adversarial | Inserted-row bookmarks are outside 1..=row_count, so SQL_FETCH_BOOKMARK behavior is undefined. | resolved — inserted-row bookmarks are row_count + k; SQLFetchScroll(SQL_FETCH_BOOKMARK) and FetchRequest.bookmark accept only 1..=row_count (inserted-row bookmark is HY111); Page.row_count unchanged; by-bookmark bulk ops accept them. | Decisions 3, 6 |
| G27 | adversarial | SQL_ADD write-back in fixed mode contradicts the SQL_UB_VARIABLE condition. | resolved — same as G13: write-back only with SQL_UB_VARIABLE; fixed mode driver-defined; cites the HY090 rule. | Context; decision 3 |
| G28 | adversarial | Request/reply bounds rely on row count and a post-build MAX_MESSAGE_SIZE check. | resolved — host applies the parameter byte budget before allocating bulk values; sidecar bounds the encoded reply by MAX_MESSAGE_SIZE and returns a whole-request HY000 failure. | Decision 7 |
| G29 | adversarial | Context says C# and Java implement set_pos; C# returns HYC00. | resolved — same as G1: corrected the context; the C# follow-up closes the gap. | Context; decision 6 |
| G30 | adversarial | Validation steps omit executed-with-no-open-cursor 24000. | resolved — added step 3: executed with no open cursor (non-query or closed cursor) is 24000 before operation validation. | Decision 3 |
| G31 | adversarial | 21S02 is whole-call only; read-only columns and per-row SQL_COLUMN_IGNORE are ambiguous. | resolved — whole-call when no bound column is updatable (ColumnDetail.updatable or unbound); per-row 21S02 when a row's bound updatable columns are all SQL_COLUMN_IGNORE; SQL_ADD has no 21S02; read-only non-ignore columns are sent and rejected per-row. | Decision 3 |
| G32 | adversarial | Base-table vs snapshot mutation contract and inserted-row visibility on re-execute are unstated. | resolved — stated the contract for all four operations and re-execute visibility; the mock mutates its snapshot and rebuilds on re-execute (spec pins the approximation). | Decisions 3, 6 |
| G33 | adversarial | SQL_ATTR_ROW_BIND_TYPE row-wise binding is not mentioned. | resolved — bulk value collection and row writes honor SQL_ATTR_ROW_BIND_TYPE and SQL_ATTR_ROW_BIND_OFFSET_PTR. | Context; decisions 3, 4 |
| G34 | reference | Column data-at-execution was deferred as HYC00 in decision 8; the reference requires SQL_NEED_DATA for SQLBulkOperations and SQLSetPos columns. | resolved — implemented the column data-at-execution flow (SQL_NEED_DATA, row-major SQLParamData cell addresses, SQLPutData chunking, SQLCancel) for SQLBulkOperations and SQLSetPos; ADR 0040 decision 8 amended and DEF-2026-12-22-bulk-data-at-execution-need-data resolved. | Decision 8; decisions 3, 4 |
