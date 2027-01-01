# 0040 — `SQLBulkOperations` and multirow `SQLSetPos`

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/ffi/statement/mod.rs`
- **Date:** 2026-12-22
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (one sidecar per environment), ADR 0002 (per-environment
  serialization, deadlines, cancel), ADR 0003 (host code placement by object),
  ADR 0004 (parameter values and conversions), ADR 0007 (gRPC transport,
  governed requests, additive evolution), ADR 0010 (scrollable cursors;
  decisions 1, 8, 10, 12, 13, 14, 15), ADR 0012 (attribute pass-through;
  decisions 2 and 3), ADR 0015 (sample implementations and conformance tiers),
  ADR 0017 (reserved-field and stage-2 removal precedent), ADR 0019
  (capability-gated additive request precedent), ADR 0026
  (`HelloRequest.supports_type_info = 13` / `HelloResponse.supports_type_info =
  18`, `Request.get_type_info = 44`), ADR 0029 (parameter arrays; operation
  array and per-row result precedent), ADR 0031 (hello capability widening),
  ADR 0036 (`HelloRequest.supports_transactions = 17` /
  `HelloResponse.supports_transactions = 23`, `Request.end_tran = 45`),
  ADR 0037 (`HelloResponse.supports_user_name = 24`),
  `docs/deferred/open.md` `DEF-2026-12-12-bulk-operations-are-out-of-v1`,
  `DEF-2026-12-22-sqlgetinfo-ca1-bit-values`,
  `DEF-2026-12-22-bulk-data-at-execution-need-data`,
  `docs/test-specs/phase-9/sqlsetpos.md`, `docs/test-specs/phase-10/`,
  `docs/developer/sidecar-guide.md`, `proto/driver.proto`,
  `proto/statement.proto`, `crates/flex-odbc-proto/build.rs`,
  `crates/flex-odbc-proto/src/lib.rs`,
  `crates/flex-odbc-server/src/authorization.rs`,
  `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/ffi/statement/attributes.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/functions.rs`, `sdk/src/odbc/result_set.rs`,
  `sdk/src/odbc/handles/statement.rs`, `test-harness/src/bin/mock_sidecar/`,
  `samples/rust-sample/`, `samples/csharp-sample/`, `samples/java-sample/`;
  Microsoft ODBC 3.5 Programmer's Reference:
  [SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbulkoperations-function?view=sql-server-ver17),
  [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17),
  [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17),
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17),
  [SQLBindCol](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlbindcol-function?view=sql-server-ver17),
  [SQLGetFunctions](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetfunctions-function?view=sql-server-ver17),
  [Block Cursors, Scrollable Cursors, and Backward Compatibility](https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/block-cursors-scrollable-cursors-and-backward-compatibility?view=sql-server-ver17),
  [Updating Data with SQLBulkOperations](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/updating-data-with-sqlbulkoperations?view=sql-server-ver17),
  [Updating Rows in the Rowset with SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/updating-rows-in-the-rowset-with-sqlsetpos?view=sql-server-ver17),
  [Deleting Rows in the Rowset with SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/deleting-rows-in-the-rowset-with-sqlsetpos?view=sql-server-ver17);
  Windows SDK `um/sqlext.h` for the numeric constants (`SQL_ADD` 4,
  `SQL_UPDATE_BY_BOOKMARK` 5, `SQL_DELETE_BY_BOOKMARK` 6,
  `SQL_FETCH_BY_BOOKMARK` 7, `SQL_ROW_PROCEED` 0, `SQL_ROW_IGNORE` 1,
  `SQL_API_SQLBULKOPERATIONS` 24, `SQL_CA1_BULK_ADD` 0x10000,
  `SQL_CA1_BULK_UPDATE_BY_BOOKMARK` 0x20000,
  `SQL_CA1_BULK_DELETE_BY_BOOKMARK` 0x40000,
  `SQL_CA1_BULK_FETCH_BY_BOOKMARK` 0x80000).
- **Amends:** ADR 0010 decision 13's deferred list and validation steps 2 and
  5: `SQL_ADD`, `SQLBulkOperations`, the `RowNumber = 0` multirow form, and
  `SQL_ATTR_ROW_OPERATION_PTR` are now implemented. The single-row
  `SetPosRequest` wire shape, the `supports_set_pos` capability, and the rest
  of decision 13 stand unchanged. ADR 0010 decision 12 (bookmarks) is
  unchanged; `SQL_ADD` assigns bookmarks to inserted rows. ADR 0012 decision 2
  gains `SQL_ATTR_ROW_OPERATION_PTR` as host-owned ARD header state and
  decision 3 drops it from the forwarded group (it is no longer `HYC00`).
  ADR 0029's operation-array and per-row-result precedent is reused.
- **Wire impact:** additive. `HelloRequest.supports_bulk_operations = 18` (next
  free; the host sets it on every hello like the other request bits) and
  `HelloResponse.supports_bulk_operations = 25` (next free). `Request.bulk =
  46` (next free) carrying a new `BulkRequest` message and `BulkOperation`
  enum in `proto/statement.proto`; the reply reuses `Response.operation = 11`
  (`OperationResponse`), adding `repeated BulkRowResult bulk_rows = 14` (next
  free) and a new `BulkRowResult` message. `bulk` is a governed request:
  `crates/flex-odbc-proto/build.rs` adds it to `GOVERNED` (25 → 26) and
  `authorization.rs` extracts its `connection_id`/`statement_id`. No
  `PROTOCOL_VERSION` bump, no new `ServerConfig` flag, no new attribute id.
  The host sends `bulk` only to a sidecar that advertised bit 25 and only
  after the host advertised bit 18; a sidecar without bit 25 never receives it
  and keeps the current behavior (`SQLBulkOperations` `HYC00`, multirow
  `SQLSetPos` `HYC00`).
- **Grill:** required — [notes](grill-notes/0040-bulk-operations-grill-notes.md)

## Context

### Shipped state

ADR 0010 decision 13 implements single-row `SQLSetPos` on an open static
snapshot: `SQL_POSITION` is host-local, and `SQL_REFRESH`/`SQL_UPDATE`/
`SQL_DELETE` send `SetPosRequest { connection_id, statement_id, row_number
(1-based absolute row), operation, lock_type, repeated SetPosValue { column,
value } }` only when the sidecar advertised `supports_set_pos`. The reply is
an `OperationResponse` (REFRESH one-row `Page`, UPDATE/DELETE
`affected_rows = 1`); the sidecar mutates its snapshot in place and tombstones
deleted rows. `SQL_ADD` is `HYC00`, `RowNumber = 0` with
`SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` is `HYC00`, and
`SQL_ATTR_ROW_OPERATION_PTR` is forwarded to the sidecar, which answers
`HYC00` (`test-harness/tests/statement_attributes.rs`). `SQLBulkOperations` is
not exported (`SQL_API_SQLBULKOPERATIONS = 24` is `false` in
`sdk/src/odbc/functions.rs`; `sdk/abi-tests/tests/connect.rs` asserts it is
not exported and `array[24] == SQL_FALSE`). `SQLGetInfo`'s static cursor
attributes carry the bookmark and positioned-update bits but none of the
`SQL_CA1_BULK_*` bits (`sdk/src/odbc/info.rs`). The mock's `set-pos` mode
advertises `supports_set_pos`; the Rust sample advertises `supports_set_pos`
in `samples/rust-sample/src/view/response_factory.rs` while its `CsvBackend`
does not override `set_pos` (a pre-existing gap); the Java sample implements
`set_pos` over its snapshot, while the C# sample advertises
`SupportsSetPos => true` but `CsvBackend.SetPos` returns `HYC00`
(`StarterGapFor("SQLSetPos")`), the same advertised-but-unimplemented gap as
the Rust sample.

`docs/deferred/open.md` records
`DEF-2026-12-12-bulk-operations-are-out-of-v1`: `SQLBulkOperations`,
`SQL_ADD`, `SQL_ATTR_ROW_OPERATION_PTR`, and the `RowNumber = 0` multirow form
are unsupported; data-at-execution columns and optimistic concurrency stay
deferred separately. `docs/roadmap.md` keeps bulk operations in "Explicitly
out of scope / future".

### Reference semantics

The reference defines four `SQLBulkOperations` operations: `SQL_ADD` (4),
`SQL_UPDATE_BY_BOOKMARK` (5), `SQL_DELETE_BY_BOOKMARK` (6), and
`SQL_FETCH_BY_BOOKMARK` (7) (numeric values from `um/sqlext.h`). They operate
on the base table or view of the current query using the bound rowset arrays
(`SQL_ATTR_ROW_ARRAY_SIZE` elements, with `SQL_ATTR_ROW_BIND_TYPE` row-wise or
column-wise binding and `SQL_ATTR_ROW_BIND_OFFSET_PTR` applied). `SQL_ADD`
does not require `SQLFetch`/`SQLFetchScroll` first: the `SQLBulkOperations`
function page and the "Block Cursors, Scrollable Cursors, and Backward
Compatibility" page say an ODBC 3.x application can call
`SQLBulkOperations(SQL_ADD)` before `SQLFetch`/`SQLFetchScroll`; the
develop-app "Updating Data with SQLBulkOperations" page's sentence that it
"can be used only after a call to SQLFetch or SQLFetchScroll" is a reference
inconsistency. `SQL_ADD` inserts the bound rows and, when column 0 is bound
and `SQL_ATTR_USE_BOOKMARKS` is `SQL_UB_VARIABLE`, writes the new bookmarks
into the bound column 0 buffers; the reference conditions write-back on
`SQL_UB_VARIABLE`, and a variable column-0 buffer length that is not the
maximum bookmark length is `HY090` (the host's `SQLBindCol` already requires
`BufferLength` 8 for `SQL_UB_VARIABLE` column 0). The by-bookmark operations
read the bookmarks from bound column 0; with bookmarks off or column 0
unbound they are `HY092`. `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`/
`SQL_DELETE_BY_BOOKMARK` at `SQL_CONCUR_READ_ONLY` are `HY092`. A column can
be ignored with `SQL_COLUMN_IGNORE`; `SQL_ATTR_ROW_OPERATION_PTR` is not
needed because rows cannot be ignored in `SQLBulkOperations`. The row status
array is set after the call (`SQL_ROW_ADDED`, `SQL_ROW_UPDATED`,
`SQL_ROW_DELETED`, `SQL_ROW_SUCCESS`, `SQL_ROW_SUCCESS_WITH_INFO`,
`SQL_ROW_ERROR`), and `SQL_ATTR_ROWS_FETCHED_PTR` receives the number of rows
affected, including error rows. After a call the block cursor position is
undefined; the application must reposition with `SQLFetchScroll` (`FIRST`,
`LAST`, `ABSOLUTE`, or `BOOKMARK`). For SQLSTATEs that can return
`SQL_SUCCESS_WITH_INFO` or `SQL_ERROR` (except `01xxx`),
`SQL_SUCCESS_WITH_INFO` is returned when an error occurs on one or more but
not all rows of a multirow operation, and `SQL_ERROR` when an error occurs on
a single-row operation; any `01xxx` warning returns `SQL_SUCCESS_WITH_INFO`
regardless of row count (including `N = 1` and all-rows-warn). The reference's
`SQLBulkOperations` SQLSTATE table has `HYC00` for an unsupported operation
and no `HY109`/`HY111` row; invalid or deleted bookmarks are therefore
driver-defined. When data-at-execution columns are present the reference
requires `SQL_NEED_DATA`; decision 8 implements that column flow.

`SQLSetPos` with `RowNumber = 0` applies `SQL_DELETE`, `SQL_REFRESH`, or
`SQL_UPDATE` to every row in the rowset whose element in the row operation
array (`SQL_ATTR_ROW_OPERATION_PTR`, ARD header `SQL_DESC_ARRAY_STATUS_PTR`)
is `SQL_ROW_PROCEED` (0, the default); `SQL_ROW_IGNORE` (1) excludes the row
and leaves it unchanged. The array affects only bulk `SQLSetPos` `SQL_DELETE`
and `SQL_UPDATE`, not `SQL_REFRESH` or `SQL_POSITION`; a null pointer means
all rows proceed (the `SQLSetPos` page's rule; the `SQLSetStmtAttr` page's
sentence that a null pointer means "the driver does not return row status
values" is a reference inconsistency). `RowNumber = 0` with `SQL_POSITION` is
`HY109`. A per-row error sets the row status element to `SQL_ROW_ERROR` and
posts SQLSTATEs with `SQL_DIAG_ROW_NUMBER`; if the driver completes the
remaining rows it returns `SQL_SUCCESS_WITH_INFO`, and if it stops it returns
`SQL_ERROR`. A whole-rowset error (for example `HYT00`) returns `SQL_ERROR`,
leaves the rowset buffers undefined, and leaves the cursor position unchanged.
With `RowNumber = 0` and `SQL_UPDATE`/`SQL_REFRESH`/`SQL_DELETE`,
`SQL_ATTR_ROWS_FETCHED_PTR` receives the number of rows operated on, and the
current row after the operation is the same as before. `SQLSetPos` after
`SQLBulkOperations` and before `SQLFetchScroll`/`SQLFetch` is `HY109` (the
`SQLSetPos` `HY109` row does not exclude `SQL_ADD`). `SQL_ADD` is deprecated
for ODBC 3.x but ODBC 3.x drivers must support it for backward compatibility;
the Driver Manager maps a 3.x application's `SQLBulkOperations(SQL_ADD)` to
`SQLSetPos(SQL_ADD)` for a 2.x driver. The reference's `SQLSetPos` example
calls `SQLSetPos(hstmt, 11, SQL_ADD, SQL_LOCK_NO_CHANGE)` with rowset size 10
and an extra row at index 10 ("Row 11 corresponds to index 10"), so
`RowNumber` selects the rowset element for `SQL_ADD`. `SQLSetPos` `SQL_UPDATE`
sets `SQL_ROW_UPDATED` or `SQL_ROW_SUCCESS_WITH_INFO`; `SQL_DELETE` sets
`SQL_ROW_DELETED`; `SQL_REFRESH` ignores the row operation array, changes
`SQL_ROW_ADDED` to `SQL_ROW_SUCCESS` and `SQL_ROW_UPDATED` to the row's new
status, and does not change `SQL_ROW_DELETED` (deleted rows continue to be
marked as deleted until the next fetch).

## Decisions

### 1. Scope and capability

Implement `SQLBulkOperations` (`SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`,
`SQL_DELETE_BY_BOOKMARK`, `SQL_FETCH_BY_BOOKMARK`), `SQL_ATTR_ROW_OPERATION_PTR`,
and the `SQLSetPos` `RowNumber = 0` multirow form (`SQL_REFRESH`, `SQL_UPDATE`,
`SQL_DELETE`), plus `SQLSetPos(SQL_ADD)` as the ODBC 3.x backward-compatibility
alias for `SQLBulkOperations(SQL_ADD)`. Column data-at-execution
(`SQLParamData`/`SQLPutData` for columns) is implemented (decision 8);
optimistic concurrency (`SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER`) stays
deferred separately.

The hello exchange gains `supports_bulk_operations` on both directions:
`HelloRequest.supports_bulk_operations = 18` (next free; the host sets it on
every hello like the other request bits) and
`HelloResponse.supports_bulk_operations = 25` (next free). The effective bulk
read capability is `supports_static_cursor && supports_bulk_operations`; a
sidecar that advertises the bulk bit without a static cursor is treated as not
capable. The effective bulk write capability additionally requires
`supports_set_pos`: the host's only writable concurrency level,
`SQL_CONCUR_LOCK`, is gated on `supports_set_pos` (ADR 0010 decision 13), so a
sidecar advertising bulk without positioned updates would otherwise advertise
write bits while every write call returns `HY092` at the effective
`SQL_CONCUR_READ_ONLY`. `SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`,
`SQL_DELETE_BY_BOOKMARK`, and multirow `SQL_UPDATE`/`SQL_DELETE` therefore
require `supports_static_cursor && supports_bulk_operations &&
supports_set_pos`; `SQL_FETCH_BY_BOOKMARK` and multirow `SQL_REFRESH` require
only `supports_static_cursor && supports_bulk_operations` (plus the existing
`supports_set_pos` gate for `SQLSetPos`). By-bookmark operations additionally
require `supports_bookmarks`: the host's existing `SQL_ATTR_USE_BOOKMARKS`
gate already refuses a non-OFF value without it, so a by-bookmark call on such
a sidecar reaches the bookmark-off `HY092` rule.

`SQLBulkOperations` is exported (`sdk/abi-tests/exported-symbols.txt`, 102 →
103 lines; 92 → 93 exports, 30 wide unchanged) and reported by
`SQLGetFunctions` (`SQL_API_SQLBULKOPERATIONS = 24` becomes `true`; supported
ids 64 → 65) regardless of the capability. That is a driver-defined choice
consistent with `SQLSetPos`, not a reference requirement: the reference's
`SQLGetFunctions` returns `SQL_TRUE` only if the function is supported, and
the application probes the cursor-attribute bits for which operations are
supported. `SQL_API_SQLBULKOPERATIONS` is added to `SIDECAR_BACKED` like
`SQL_API_SQLSETPOS`; `SIDECAR_BACKED` is the host's sidecar-backed
classification, not a capability gate. Without the effective bulk capability,
`SQLBulkOperations` returns `HYC00` after the state and operation validation
(decision 3).

`SQLGetInfo`'s `SQL_STATIC_CURSOR_ATTRIBUTES1` adds `SQL_CA1_BULK_ADD`
(0x10000) with the effective bulk write capability,
`SQL_CA1_BULK_UPDATE_BY_BOOKMARK` (0x20000) |
`SQL_CA1_BULK_DELETE_BY_BOOKMARK` (0x40000) with the effective bulk write
capability and `supports_bookmarks`, and `SQL_CA1_BULK_FETCH_BY_BOOKMARK`
(0x80000) with the effective bulk read capability and `supports_bookmarks`.
The values are the standard `um/sqlext.h` values (confirmed by the SQL Server
baseline capture `SQL_STATIC_CURSOR_ATTRIBUTES1 = 0x8124F`, which includes
`0x80000`). The pre-existing `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE`
constants in `sdk/src/odbc/mod.rs` are non-standard
(0x20/0x80/0x100/0x200/0x400) and are pinned by the phase-9 spec and tests;
they are recorded as a separate deferred fix
(`DEF-2026-12-22-sqlgetinfo-ca1-bit-values`, which also verifies
`SQL_CA2_CRC_EXACT` against `um/sqlext.h`) rather than changed here.
Forward-only and capability-less static cursors keep their current bits. No
new `SQLGetInfo` bit is added for multirow `SQLSetPos`: the existing
`SQL_CA1_POS_*` bits cover `SQLSetPos`, and the reference defines no separate
bulk-`SQLSetPos` bit.

### 2. Wire shape

Additive, no `PROTOCOL_VERSION` bump. `Request.bulk = 46` (next free) carries
`BulkRequest` in `proto/statement.proto`:

```proto
enum BulkOperation {
    BULK_OPERATION_UNSPECIFIED = 0;
    BULK_OPERATION_ADD = 1;
    BULK_OPERATION_UPDATE_BY_BOOKMARK = 2;
    BULK_OPERATION_DELETE_BY_BOOKMARK = 3;
    BULK_OPERATION_FETCH_BY_BOOKMARK = 4;
    BULK_OPERATION_REFRESH_ROWS = 5;
    BULK_OPERATION_UPDATE_ROWS = 6;
    BULK_OPERATION_DELETE_ROWS = 7;
}

message BulkRow {
    uint64 bookmark = 1;   // 1-based snapshot position for by-bookmark ops; 0 otherwise
    uint64 row_number = 2; // 1-based absolute snapshot row for multirow SQLSetPos; 0 otherwise
    repeated SetPosValue values = 3; // bound column values for ADD/UPDATE_BY_BOOKMARK/UPDATE_ROWS
}

message BulkRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    BulkOperation operation = 3;
    repeated BulkRow rows = 4;
}
```

The reply reuses `Response.operation = 11` (`OperationResponse`), adding
`repeated BulkRowResult bulk_rows = 14` (next free; fields 1–13 are used) and
a new `BulkRowResult` message:

```proto
message BulkRowResult {
    bool success = 1;
    string sql_state = 2;
    string error_message = 3;
    repeated Diagnostic diagnostics = 4;
    Row row = 5;       // FETCH_BY_BOOKMARK / REFRESH_ROWS: the refreshed row
    uint64 bookmark = 6; // ADD: the new bookmark; by-bookmark ops: echoes the request bookmark
}
```

`bulk_rows` carries one result per request row, in request order. A per-row
failure is `success = false` with `sql_state`/`error_message`/`diagnostics`;
the host maps it to `SQL_ROW_ERROR` and posts the diagnostics with
`SQL_DIAG_ROW_NUMBER` set to the 1-based rowset element. A whole-request
failure (unknown connection, no static snapshot, invalid operation, missing
capability) uses the top-level `OperationResponse.success = false` with
`sql_state`/`error_message`/`diagnostics` and an empty `bulk_rows`; the host
maps it through the reply and returns `SQL_ERROR` with the rowset buffers
undefined and the cursor position unchanged.

`bulk` is a governed request: `crates/flex-odbc-proto/build.rs` adds `"bulk"`
to `GOVERNED` (25 → 26) and `authorization.rs` extracts its `connection_id`
and `statement_id` like `set_pos`; `crates/flex-odbc-proto/src/lib.rs` adds
`Operation::Bulk` to the operation list (governed partition 26/11, 37 names).
No new `Response.body` entry, no new `ServerConfig` flag, no new attribute id.
The host sends `bulk` only when the sidecar advertised
`supports_bulk_operations` (and a static cursor); a sidecar without the bit
never receives it.

A new request is preferred over extending `SetPosRequest`: `SetPosRequest` is
single-row and gated by `supports_set_pos`, so a new request keeps the
existing single-row wire shape and sidecar behavior unchanged and lets the
bulk capability gate the new path independently. The multirow `SQLSetPos`
form uses the same `BulkRequest` with `REFRESH_ROWS`/`UPDATE_ROWS`/
`DELETE_ROWS`, so one sidecar handler serves both entrypoints.

### 3. `SQLBulkOperations` host semantics

The reference leaves precedence open, so the host validates in this fixed
order:

1. Handle and connection: a stale or disconnected handle is
   `SQL_INVALID_HANDLE`; the need-data gate is `HY010`.
2. The statement is not in an executed state (never executed, or prepared but
   not executed): `HY010`.
3. The statement is executed but has no open cursor (a non-query, or a query
   whose cursor was closed by `SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`):
   `24000`.
4. An invalid `Operation` (not `SQL_ADD` 4, `SQL_UPDATE_BY_BOOKMARK` 5,
   `SQL_DELETE_BY_BOOKMARK` 6, or `SQL_FETCH_BY_BOOKMARK` 7): `HY092`.
5. A forward-only cursor (no static snapshot): `HYC00` (the reference's
   `SQLBulkOperations` table has `HYC00`, not `HY109`).
6. No effective bulk capability: `HYC00`. For `SQL_ADD`,
   `SQL_UPDATE_BY_BOOKMARK`, and `SQL_DELETE_BY_BOOKMARK` the effective bulk
   capability includes `supports_set_pos` (decision 1);
   `SQL_FETCH_BY_BOOKMARK` requires only `supports_static_cursor &&
   supports_bulk_operations`.
7. `SQL_ADD`, `SQL_UPDATE_BY_BOOKMARK`, or `SQL_DELETE_BY_BOOKMARK` on an
   effective `SQL_CONCUR_READ_ONLY` cursor: `HY092`. `SQL_FETCH_BY_BOOKMARK`
   is allowed at read-only.
8. For `SQL_UPDATE_BY_BOOKMARK`, `SQL_DELETE_BY_BOOKMARK`, or
   `SQL_FETCH_BY_BOOKMARK`: `SQL_ATTR_USE_BOOKMARKS` is `SQL_UB_OFF` or
   column 0 is not bound: `HY092`.
9. `SQL_ADD` with a bound column greater than the result column count:
   `07009` (whole-call).
10. `SQL_UPDATE_BY_BOOKMARK` with no updatable bound column (every bound
    column is read-only per `ColumnDetail.updatable` or unbound): `21S02`
    (whole-call). A row whose bound updatable columns are all
    `SQL_COLUMN_IGNORE` is a per-row `21S02` error (status `SQL_ROW_ERROR`,
    return code per the multirow rule). `SQL_ADD` has no `21S02`: a row whose
    bound columns are all `SQL_COLUMN_IGNORE` inserts a row of defaults.
11. Per-row value and bookmark validation, then the request.

The operation applies to all `N = SQL_ATTR_ROW_ARRAY_SIZE` rowset elements
(1..=65535, with `SQL_ATTR_ROW_BIND_TYPE` row-wise or column-wise binding and
`SQL_ATTR_ROW_BIND_OFFSET_PTR` applied). `SQL_ATTR_ROW_OPERATION_PTR` is
ignored: rows cannot be ignored in `SQLBulkOperations`.

**Value collection.** A bulk value collector (not the single-row
`collect_update_values`, which rejects column 0 with `07009` and returns
`21S02` on empty values) skips column 0 (by-bookmark operations require it
bound; `SQL_ADD` may bind it for bookmark write-back), rejects a bound column
greater than the result column count with `07009`, and applies the reference
value rules to columns 1..=result columns: `SQL_COLUMN_IGNORE` omits the
column, `SQL_NULL_DATA` sends a null cell, a data-at-execution length enters
the column data-at-execution flow (decision 8), with a non-null data pointer
`SQL_NTS` reads
NUL-terminated data on `SQL_C_CHAR`/`SQL_C_WCHAR`/`SQL_C_BINARY` and any
other negative length is `HY090` (the reference names `SQL_C_CHAR`/
`SQL_C_BINARY`; `SQL_C_WCHAR` is its Unicode twin), and a null data pointer
on a column that is neither NULL nor ignored is `HY009` (host-defined: the
reference is silent for `SQLBulkOperations`, and its HY090 negative-length
clause applies only when the data value is not a null pointer). A read-only
column with a non-ignore indicator is sent and rejected per-row by the
sidecar.

- **`SQL_ADD`.** Each rowset element is a row to insert. The sidecar inserts
  each row into the base table and adds it to the snapshot's inserted-row set,
  assigning a new bookmark `row_count + k` (monotonically increasing, beyond
  the static fetch-order range `1..=row_count`); the inserted row is
  addressable by bookmark for later by-bookmark operations but does not join
  the static result set's fetch order (an insensitive cursor's result set is
  fixed), and `Page.row_count` remains the static fetch-order count. The
  reply's `bookmark` is written into bound column 0 for that rowset element
  only when `SQL_ATTR_USE_BOOKMARKS` is `SQL_UB_VARIABLE` and column 0 is
  bound (8-byte little-endian; the existing `SQLBindCol` column-0
  `BufferLength` 8 `HY090` rule applies); fixed mode (`SQL_UB_FIXED`/
  `SQL_UB_ON`) does not write back (driver-defined). Row status:
  `SQL_ROW_ADDED` on success, `SQL_ROW_ERROR` on failure. `SQL_ADD` does not
  require `SQLFetch`/`SQLFetchScroll` first.
- **`SQL_UPDATE_BY_BOOKMARK`.** Each rowset element's column-0 bookmark
  identifies the target row; bound columns 1..=result columns are the update
  values (the same value rules as `SQL_ADD`). The sidecar updates the base
  table and the target snapshot row's cells. Row status: `SQL_ROW_UPDATED` on
  success, `SQL_ROW_ERROR` on failure.
- **`SQL_DELETE_BY_BOOKMARK`.** Each rowset element's column-0 bookmark
  identifies the target row; the sidecar deletes it from the base table and
  tombstones the snapshot row. Row status: `SQL_ROW_DELETED` on success,
  `SQL_ROW_ERROR` on failure.
- **`SQL_FETCH_BY_BOOKMARK`.** Each rowset element's column-0 bookmark
  identifies the row to fetch; the sidecar reads the snapshot row (including
  inserted rows) and returns it. The host writes it into the bound buffers at
  that rowset element (including column 0 bookmark and per-row warnings
  `01004`/`01S07` → `SQL_ROW_SUCCESS_WITH_INFO`). Row status:
  `SQL_ROW_SUCCESS` (or `SQL_ROW_SUCCESS_WITH_INFO` on a per-row warning),
  `SQL_ROW_ERROR` on failure.

**Bookmark validation (driver-defined; the reference is silent).** A zero,
null (`SQL_NULL_DATA`), or out-of-range bookmark is a per-row error `HY111`
(consistent with `SQL_FETCH_BOOKMARK`); a bookmark naming a deleted row is a
per-row error `HY109` (consistent with `SQLSetPos`'s deleted-row rule). A
bookmark naming a row inserted by `SQL_ADD` is valid for the by-bookmark
operations. `SQLFetchScroll(SQL_FETCH_BOOKMARK)` and `FetchRequest.bookmark`
accept only `1..=row_count` (the static fetch order); an inserted-row bookmark
is `HY111` for `SQLFetchScroll`.

**Row status and rows fetched.** The row status array is written for all `N`
rowset elements; a null status pointer is not an error.
`SQL_ATTR_ROWS_FETCHED_PTR` receives the number of rows affected by the call,
including error rows (the reference's `SQLSetStmtAttr` text); for
`SQLBulkOperations` this is `N`. A null pointer writes nothing.

**Return code.** `SQL_SUCCESS` when every row succeeds and no per-row warning
occurs; `SQL_SUCCESS_WITH_INFO` when any `01xxx` warning occurs (regardless of
row count, including `N = 1` and all-rows-warn) or when a non-`01xxx` error
occurs on one or more but not all rows (per-row diagnostics carry
`SQL_DIAG_ROW_NUMBER`); `SQL_ERROR` when every row fails (including `N = 1`)
or a whole-call error occurs. Whole-call errors leave the rowset buffers
undefined and the cursor position unchanged.

**Cursor position.** After any `SQLBulkOperations` call that reaches the wire
(including an all-fail `SQL_ERROR` reply) the block cursor position is
undefined. The host leaves the rowset position unchanged, applies the same
in-place cursor updates as single-row `SQLSetPos` for rows in the current
buffered page (update cells, mark deleted rows), and sets a
`bulk_position_undefined` flag. The flag is not set when validation fails
before the request. While the flag is set, `SQLSetPos` (any operation,
including `SQL_ADD`) returns `HY109` (the reference's `SQLSetPos` `HY109`:
"SQLSetPos was called after SQLBulkOperations was called and before
SQLFetchScroll or SQLFetch was called"). The flag is cleared by `SQLFetch`,
`SQLFetchScroll`, `SQLCloseCursor`, `SQLFreeStmt(SQL_CLOSE)`, a new execute
(`SQLExecDirect`/`SQLExecute`), and `SQLPrepare`; a `SQLFetch`/`SQLFetchScroll`
call that reaches the cursor clears it (including `SQL_NO_DATA`), while a call
rejected before touching the cursor leaves it set. A second `SQLBulkOperations`
is allowed and keeps the flag set. `SQL_ADD` does not add rows to the buffered
page.

**Post-bulk fetch orientations.** The host leaves the rowset position
unchanged; after bulk, `SQLFetch` and `SQLFetchScroll` with `NEXT`/`PRIOR`/
`RELATIVE` continue from the unchanged position (driver-defined; the
reference says the position is undefined), and `FIRST`/`LAST`/`ABSOLUTE`/
`BOOKMARK` reposition as usual.

**`SQLExtendedFetch` mixing.** `SQLBulkOperations` after `SQLExtendedFetch` on
the same cursor is `HY010` (the reference's `HY010` (DM) rule; the host
already tracks the fetch-mode mixing rule for `SQLFetch`/`SQLFetchScroll`).

**`SQLSetPos(SQL_ADD)` alias.** `SQLSetPos(SQL_ADD)` is accepted as the ODBC
3.x backward-compatibility alias for `SQLBulkOperations(SQL_ADD)` when the
effective bulk write capability is present. It honors `RowNumber`:
`RowNumber = 0` inserts all `N` rowset elements (same as
`SQLBulkOperations(SQL_ADD)`); `RowNumber = n` (1-based) inserts the single
rowset element `n`, with the reference example's extra-row convention
allowing `n = rowset_size + 1` (the element at index `rowset_size`); `n >
rowset_size + 1` is `HY107`. `LockType` must be `SQL_LOCK_NO_CHANGE` (else
the existing `HYC00`/`HY092`), and the validation, status, rows-fetched, and
cursor-position rules are `SQLBulkOperations(SQL_ADD)`'s. Without the bulk
write capability, `SQLSetPos(SQL_ADD)` stays `HYC00` (existing behavior). The
alias is routed before the `SQLSetPos` cursor-position checks, so a
forward-only cursor is `HYC00` (like `SQLBulkOperations`), not `HY109`; the
`bulk_position_undefined` check still runs first, so `SQLSetPos(SQL_ADD)`
after `SQLBulkOperations` is `HY109`.

### 4. `SQLSetPos` multirow (`RowNumber = 0`)

`RowNumber = 0` with `SQL_POSITION` is `HY109` (existing). `RowNumber = 0`
with `SQL_REFRESH`, `SQL_UPDATE`, or `SQL_DELETE` requires the existing
`supports_set_pos` gate and the new effective bulk capability; without the
bulk capability it stays `HYC00` (existing behavior). Validation order: the
existing `SQLSetPos` cursor-shape checks (forward-only `HY109`, no positioned
rowset `24000`) precede the `RowNumber = 0` capability check; `HYC00` is
existing behavior only for a positioned static cursor without the bulk
capability.

The row operation array applies only to multirow `SQLSetPos` `SQL_UPDATE`/
`SQL_DELETE`; `REFRESH_ROWS` ignores it and targets all `N` elements, and
`SQL_POSITION`, single-row `SQLSetPos`, and `SQLBulkOperations` ignore it.
For `UPDATE_ROWS`/`DELETE_ROWS`, the operation applies to every rowset element
`0..N-1` whose row operation array element is `SQL_ROW_PROCEED` (0), or to
every element when the row operation pointer is null. `SQL_ROW_IGNORE` (1)
excludes the row; an ignored row remains unchanged (its row data and its
status element are untouched). Any value other than `SQL_ROW_IGNORE` proceeds
(driver-defined, consistent with the parameter-array operation array,
ADR 0029). A null pointer means all rows proceed (the `SQLSetPos` rule; the
`SQLSetStmtAttr` sentence is a reference inconsistency).

For each targeted rowset element `i` (0-based), the target absolute row is
`rowset_first_row + i` (the same mapping as single-row `RowNumber = i + 1`).
For `UPDATE_ROWS`/`DELETE_ROWS`, a target row whose status is `SQL_ROW_NOROW`,
`SQL_ROW_DELETED`, or `SQL_ROW_ERROR`, or that is not in the snapshot, is a
per-row error `HY109` (status `SQL_ROW_ERROR`, diagnostic with
`SQL_DIAG_ROW_NUMBER`), not a whole-call error. For `REFRESH_ROWS`, a
`SQL_ROW_DELETED` row is skipped and its status remains `SQL_ROW_DELETED` (no
`HY109`/`SQL_ROW_ERROR`), and a `SQL_ROW_NOROW` element is skipped and its
status remains `SQL_ROW_NOROW`; the remaining elements are refreshed.

The host sends one `BulkRequest` with `REFRESH_ROWS`/`UPDATE_ROWS`/
`DELETE_ROWS` and one `BulkRow { row_number: absolute }` per targeted row
(`UPDATE_ROWS` carries the bound values for that rowset element, the same
value rules as `SQL_ADD`/`SQL_UPDATE_BY_BOOKMARK`). The sidecar processes each
row independently and returns one `BulkRowResult` per request row, in order.

- **Per-row success.** `REFRESH_ROWS` writes the returned row into the bound
  buffers at that rowset element (including column 0 bookmark; per-row
  warnings `01004`/`01S07` → `SQL_ROW_SUCCESS_WITH_INFO`) and sets status
  `SQL_ROW_SUCCESS` (or `SQL_ROW_SUCCESS_WITH_INFO` on a per-row warning).
  `UPDATE_ROWS` merges the updated cells into the buffered page (when the row
  is in the current page) and sets status `SQL_ROW_UPDATED` (or
  `SQL_ROW_SUCCESS_WITH_INFO` on a per-row warning). `DELETE_ROWS` marks the
  cursor row deleted and sets status `SQL_ROW_DELETED`.
- **Per-row failure.** Status `SQL_ROW_ERROR` and diagnostics with
  `SQL_DIAG_ROW_NUMBER`.
- **Whole-rowset error.** A sidecar whole-request failure, timeout, or
  transport failure is `SQL_ERROR`, with the rowset buffers undefined and the
  cursor position unchanged.
- **Current row.** The current row after the operation is the same as before
  the operation (the reference); the host does not change the cursor's current
  row or position, and `SQL_ATTR_ROW_NUMBER` is unchanged.
- **Rows fetched.** `SQL_ATTR_ROWS_FETCHED_PTR` receives the number of rows
  the operation targeted, including error rows: for `UPDATE_ROWS`/
  `DELETE_ROWS`, the proceeding rows (excluding `SQL_ROW_IGNORE`); for
  `REFRESH_ROWS`, the non-skipped elements (all `N` except `SQL_ROW_NOROW`/
  `SQL_ROW_DELETED`). A null pointer writes nothing.
- **Return code.** `SQL_SUCCESS` when all targeted rows succeed and no
  per-row warning occurs; `SQL_SUCCESS_WITH_INFO` when any `01xxx` warning
  occurs (regardless of row count) or a non-`01xxx` error occurs on one or
  more but not all targeted rows; `SQL_ERROR` when every targeted row fails or
  a whole-rowset error occurs. Zero targeted rows (all ignored for
  `UPDATE_ROWS`/`DELETE_ROWS`, or all skipped for `REFRESH_ROWS`) is
  `SQL_SUCCESS` with rows-fetched 0.

The existing single-row `SQLSetPos` validation and behavior (`RowNumber != 0`)
is unchanged, except `SQL_ADD` is now the bulk alias (decision 3), the
`bulk_position_undefined` flag returns `HY109`, and `SQL_UPDATE` follows the
reference value rules (`SQL_NULL_DATA` null, `SQL_COLUMN_IGNORE` omitted,
data-at-execution enters the column flow (decision 8), `SQL_NTS` NUL-terminated on `SQL_C_CHAR`/
`SQL_C_WCHAR`/`SQL_C_BINARY`, any other negative length `HY090`, a null data
pointer with length 0 `HY009` (host-defined), and a null data pointer with
any other non-NULL/non-ignore/non-data-at-execution length `HY090`).

### 5. `SQL_ATTR_ROW_OPERATION_PTR`

`SQL_ATTR_ROW_OPERATION_PTR` becomes host-owned, stored in the effective ARD
header `SQL_DESC_ARRAY_STATUS_PTR` (like `SQL_ATTR_PARAM_OPERATION_PTR` in the
APD, ADR 0029). `SQLSetStmtAttr(SQL_ATTR_ROW_OPERATION_PTR, ptr)` stores the
pointer (any address, including null); `SQLGetStmtAttr` reads it back;
`SQLSetDescField`/`SQLGetDescField` on the ARD header
`SQL_DESC_ARRAY_STATUS_PTR` share the same store. The host never forwards it
to the sidecar; the mock drops `SQL_ATTR_ROW_OPERATION_PTR` from its `HYC00`
arm (the host never forwards it, so no explicit mock arm is needed).
`value_width` adds `SQL_ATTR_ROW_OPERATION_PTR` to the pointer-width list.

The array holds `SQLUSMALLINT` elements: `SQL_ROW_PROCEED` (0) and
`SQL_ROW_IGNORE` (1). The host reads the elements for the rowset size at the
time of the `SQLSetPos` call. Only `SQL_ROW_IGNORE` ignores; every other value
proceeds. The array is host-side only and does not cross the wire: the host
filters the rows before building the `BulkRequest`.

### 6. Sidecar contract, mock, and samples

The sidecar's static snapshot gains inserted rows. The base-table versus
snapshot contract: `SQL_ADD` inserts each row into the base table and adds it
to the snapshot's inserted-row set with a new bookmark `row_count + k`;
`SQL_UPDATE_BY_BOOKMARK` updates the base table and the snapshot row's cells;
`SQL_DELETE_BY_BOOKMARK` deletes from the base table and tombstones the
snapshot row; `SQL_FETCH_BY_BOOKMARK` reads the snapshot row (including
inserted rows). A later execute sees the base table's current contents
(inserted rows visible, deleted rows gone). Inserted rows are addressable by
bookmark for by-bookmark operations but do not join the static result set's
fetch order; `Page.row_count` remains the static fetch-order count and
`FetchRequest.bookmark` accepts only `1..=row_count`. The snapshot's existing
tombstone behavior applies to inserted rows too (a deleted inserted row is
`HY109`). The sidecar's `bulk` handler validates the connection, statement,
snapshot, operation, and capability; whole-request failures use the top-level
`OperationResponse`, and per-row failures use `BulkRowResult`. The sidecar
does not know about `SQL_ATTR_ROW_OPERATION_PTR` (the host filters).

The mock gains a `bulk` mode that advertises `supports_static_cursor`,
`supports_bookmarks`, `supports_set_pos`, and `supports_bulk_operations`; the
existing `set-pos` mode keeps `supports_bulk_operations = false` so the
capability-absent paths stay testable. The mock's `bulk` handler implements
`ADD` (insert into the snapshot's inserted rows and assign a bookmark),
`UPDATE_BY_BOOKMARK`, `DELETE_BY_BOOKMARK`, `FETCH_BY_BOOKMARK`,
`REFRESH_ROWS`, `UPDATE_ROWS`, and `DELETE_ROWS`, with per-row outcomes and
failure modes (out-of-range/deleted bookmark, invalid column, whole-request
failure). The mock has no separate base table; its `bulk` handler mutates the
snapshot's rows and inserted-row set, and a re-execute rebuilds the snapshot
from the mock's query result (the spec pins the mock's approximation).
`request_name` maps `Bulk` → `"bulk"`; the `server_operation_enum` list adds
`"bulk"` (the `ffi_hot_path` `NAMED_FUNCTIONS` list is Rust function names,
not operations; if a new long function is added, add its Rust name there).

The Rust sample implements the `bulk` request over its CSV snapshot and
advertises `supports_bulk_operations`; the shared snapshot mutation also
covers the existing `set_pos` path (the sample currently advertises
`supports_set_pos` while `CsvBackend` returns `HYC00`; the coder closes that
gap because the bulk path needs the same snapshot mutation). The sample's
`UNIMPLEMENTED_FUNCTIONS` list does not add `SQLBulkOperations` or `SQLSetPos`.
The C# and Java samples are follow-up tasks (`sample-csharp-bulk-operations`,
`sample-java-bulk-operations`); the C# follow-up also closes the C# `set_pos`
advertised-but-`HYC00` gap. In this PR the coder updates both
`GovernedOperation`/`governedOperation` switches to map `Bulk` → `"bulk"`
(and the `buildContext` ids), bumps `server_operation_enum.rs`'s
`fields.len()` 36 → 37 and `GOVERNED` 25 → 26, and updates any hello literal
needed to compile; `RequestRouter.cs`/`RequestRouter.java` already have
`default:` arms, so no routing arm is needed. They do not advertise
`supports_bulk_operations` in this PR.

Guard tests: `test-harness/tests/statement_attributes.rs`'s
`SQL_ATTR_ROW_OPERATION_PTR` `HYC00` assertion becomes a host-owned round-trip
test; `CursorCapabilities` stays three fields (the effective bulk capability
is computed from `SidecarCapabilities`, so `domain_types.rs`'s guard stays).

`docs/developer/sidecar-guide.md` documents the new capability, request,
reply, and snapshot contract; `docs/developer/odbc-support.md`,
`docs/developer/conformance-matrix.md`, `README.md` counts, `docs/roadmap.md`
(the Phase 9 note and the out-of-scope bullet), and `docs/deferred/open.md`
plus the archive (resolve `DEF-2026-12-12-bulk-operations-are-out-of-v1`; add
`DEF-2026-12-22-sqlgetinfo-ca1-bit-values` and
`DEF-2026-12-22-bulk-data-at-execution-need-data`) are updated. Operator
drafts under `docs/agent-changes/` update `.claude/rules/wire-protocol.md` and
`.claude/rules/odbc-behavior.md` for the new capability, request, and
behavior.

### 7. Memory and bounds

The rowset size is capped at `MAX_ROW_ARRAY_SIZE` (65,535) by the existing
`SQL_ATTR_ROW_ARRAY_SIZE` rule, so a bulk request carries at most 65,535 rows.
The host applies the existing parameter byte budget (`MAX_MESSAGE_SIZE -
skeleton.encoded_len()`) before allocating bulk values: it builds the request
incrementally and stops with `SQL_ERROR`/`HY000` before allocating the next
row's values when the budget is exceeded; the final
`Request::encoded_len() <= MAX_MESSAGE_SIZE` check remains, and an oversize
host-built request never marks the transport dead (existing rule). The sidecar
bounds the encoded reply by `MAX_MESSAGE_SIZE` and returns a whole-request
`HY000` failure with empty `bulk_rows` if the reply would exceed the bound.
Each `BulkRowResult` carries at most one row (for `FETCH_BY_BOOKMARK`/
`REFRESH_ROWS`), and the host retains at most `MAX_RECORDS` (16) diagnostic
records. The host allocates the request rows and reply results proportional to
the rowset size; the sidecar processes rows in order without retaining them
beyond the snapshot.

### 8. Data-at-execution columns and deferred items

- **Amended (2026-12-24, data-at-execution-phase-gaps):** column
  data-at-execution (`SQLParamData`/`SQLPutData` for columns) is implemented.
  A targeted bound column whose indicator is `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC(length)` makes
  `SQLBulkOperations(SQL_ADD / SQL_UPDATE_BY_BOOKMARK)`, multirow
  `SQLSetPos(SQL_UPDATE, RowNumber = 0)`, and `SQLSetPos(SQL_ADD)` return
  `SQL_NEED_DATA` (99) with no request and no status, buffer,
  `bulk_position_undefined`, or cursor change. `SQLParamData` reports each
  cell's bound `TargetValuePtr` address (`Bound Address + Binding Offset +
  ((Row Number - 1) x Element Size)`, row-major over targeted rows then
  ascending bound column) and returns `SQL_NEED_DATA`; `SQLPutData` supplies
  chunks under the existing parameter rules; the final `SQLParamData`
  assembles the values and performs the operation through the existing
  bulk/setpos request path, returning the operation's code. `SQLCancel` ends
  the sequence (`SQL_SUCCESS`, no request). Single-row
  `SQLSetPos(SQL_UPDATE, RowNumber != 0)` follows the phase-9 spec flow. Only
  value-carrying operations inspect data-at-execution indicators. The wire
  shape is unchanged. Resolves
  `DEF-2026-12-22-bulk-data-at-execution-need-data`.
- Optimistic concurrency (`SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER`): the
  existing substitution to `SQL_CONCUR_LOCK` with `01S02`; no row-version or
  value comparison.
- `SQL_ATTR_ROW_OPERATION_PTR` for `SQLBulkOperations`: the reference says
  rows cannot be ignored there; the host ignores the array.
- C# and Java sample full support: follow-up tasks.
- `SQL_ATTR_ROW_STATUS_PTR` set between `SQLFetch` and `SQLBulkOperations`
  (`HY011`) is a (DM) rule for ODBC 2.x drivers; the host reads the pointer at
  call time and does not enforce it.
- `SQL_ROW_SUCCESS_WITH_INFO` for `SQL_UPDATE` per-row warnings: the host maps
  a per-row warning to `SQL_ROW_SUCCESS_WITH_INFO`; the mock's update path
  does not currently produce warnings (the spec pins the mapping).
- Pre-existing `SQL_CA1_POS_*`/`SQL_CA1_LOCK_NO_CHANGE` constants in
  `sdk/src/odbc/mod.rs` are non-standard (0x20/0x80/0x100/0x200/0x400) and
  pinned by the phase-9 spec and tests; recorded as
  `DEF-2026-12-22-sqlgetinfo-ca1-bit-values` (also verify
  `SQL_CA2_CRC_EXACT` against `um/sqlext.h`).

## Alternatives considered

- **Extend `SetPosRequest` with repeated rows and new operation values.**
  Rejected: it changes the existing single-row request's shape and capability
  gate; a new `BulkRequest` keeps the single-row path unchanged and lets the
  bulk capability gate the new path independently.
- **One `SetPosRequest` per row.** Rejected: it multiplies round trips, loses
  the multirow return-code rule (`SQL_SUCCESS_WITH_INFO` when some rows fail),
  and cannot express `SQL_ADD`'s bookmark assignment atomically.
- **Send the row operation array to the sidecar.** Rejected: host-side
  filtering keeps the wire simple and the sidecar unaware of the
  application's array; the host already owns the ARD header.
- **Append `SQL_ADD` rows to the static result set.** Rejected: a static
  (insensitive) cursor's result set is fixed; inserted rows are addressable by
  bookmark but do not join the fetch order.
- **Leave `SQLSetPos(SQL_ADD)` as `HYC00`.** Rejected: the reference requires
  ODBC 3.x drivers to support `SQL_ADD` for backward compatibility; the alias
  is cheap once `SQLBulkOperations(SQL_ADD)` exists.
- **Make `SQL_CONCUR_LOCK` available with bulk alone.** Rejected: it would
  amend ADR 0010 decision 13's concurrency rule and change
  `SQL_SCROLL_CONCURRENCY`/`SQL_CA2_LOCK_CONCURRENCY`; gating bulk writes on
  `supports_set_pos` keeps the existing concurrency model.

## Consequences

- **Positive:** `SQLBulkOperations` and multirow `SQLSetPos` are implemented
  with an additive wire shape; existing sidecars without the capability keep
  their behavior; the host, mock, and Rust sample exercise the path; the
  deferred entry is resolved.
- **Negative:** the host grows a bulk path with per-row diagnostics and
  bookmark handling; the mock and Rust sample grow snapshot insertion; the C#
  and Java samples lag until their follow-ups; two pre-existing defects are
  recorded as deferred entries rather than fixed here.
- **Risks:** the per-row error mapping and return-code rules are subtle; the
  spec pins them with tests. The `bulk_position_undefined` flag adds a cursor
  state; the spec pins its set and clear points.

## References

- Microsoft ODBC 3.5 Programmer's Reference: `SQLBulkOperations`, `SQLSetPos`,
  `SQLSetStmtAttr`, `SQLFetch`, `SQLGetInfo`, `SQLBindCol`, `SQLGetFunctions`,
  Block Cursors/Scrollable Cursors/Backward Compatibility, Updating Data with
  SQLBulkOperations, Updating Rows in the Rowset with SQLSetPos, Deleting Rows
  in the Rowset with SQLSetPos (links above).
- Windows SDK `um/sqlext.h` for the numeric constants.
- ADR 0010 (scrollable cursors; decisions 12–15), ADR 0012 (attribute
  pass-through), ADR 0029 (parameter arrays), ADR 0036 (`SQLEndTran`
  forwarding), ADR 0037 (`SQL_USER_NAME` forwarding).
- `docs/test-specs/phase-9/sqlsetpos.md`, `docs/test-specs/phase-10/`.
- `docs/deferred/open.md` `DEF-2026-12-12-bulk-operations-are-out-of-v1`,
  `DEF-2026-12-22-sqlgetinfo-ca1-bit-values`.

## Implementation status

Proposed. Implementation follows the tester's phase-10 spec and fixture
commit; the ADR is amended if the grill changes a decision.
