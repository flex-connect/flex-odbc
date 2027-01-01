# ADR 0010: Scrollable cursors, SQLFetchScroll, and SQLExtendedFetch

- **Status:** Accepted and implemented. `9-scroll-fetch-spec`,
  `9-scroll-cursor-wire`, `9-sql-fetch-scroll`, and `9-sql-extended-fetch`
  landed; `SQLFetchScroll` and `SQLExtendedFetch` are exported.
  `9-sql-retrieve-data-off` later landed the `SQL_RD_OFF` fetch gate
  (decision 5). Decision 12 amends the original scope to add static-cursor
  bookmarks, column 0, and `SQL_FETCH_BOOKMARK` (task `9-cursor-bookmarks`).
  Decision 13 adds positioned `SQL_POSITION`/`SQL_REFRESH`/`SQL_UPDATE`/
  `SQL_DELETE` (task `9-sqlsetpos-positioned-updates`). Decision 14 implements
  the bookmark descriptor record (task `9-bookmark-descriptor-record`).
  Decision 15 advertises `SQL_GD_BLOCK` and allows `SQLGetData` on a scrollable
  block rowset (task `block-cursor-sqlgetdata`).
  Decision 10 lists the remaining deferred cursor features.
- **Implementation:** implemented — `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/handles/statement.rs`
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `9-scroll-fetch-adr`)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (IPC concurrency,
  deadlines, cancellation), ADR 0003 (ODBC object model), ADR 0004 (parameter
  values on the wire)
- **Amends:** `docs/roadmap.md`. Scrollable fetch moves out of "Explicitly out
  of scope / future" and becomes Phase 9; positioned updates and bookmarks stay
  out of scope.
- **Wire impact:** additive to protocol version 1. `ExecuteRequest` and
  `ExecDirectRequest` gain `static_cursor` and `row_limit`; `FetchRequest`
  gains `start_row`; `Page` gains `first_row` and `row_count`; the `hello`
  handshake gains `supports_static_cursor`. No existing field changes and no
  `PROTOCOL_VERSION` bump. A sidecar that does not advertise the capability
  never receives the new fetch shape.

## Context

The driver is forward-only. `SQLFetch` consumes the `Page` buffered by the last
successful execute, requests another `Page` when the buffered one reports
`has_more`, and writes a rowset into the application's bindings. The rowset
attributes (`SQL_ATTR_ROW_ARRAY_SIZE`, `SQL_ATTR_ROW_STATUS_PTR`,
`SQL_ATTR_ROWS_FETCHED_PTR`) already work, and `SQL_ATTR_ROW_NUMBER` reports
the positioned row. `SQL_ATTR_CURSOR_TYPE` accepts only
`SQL_CURSOR_FORWARD_ONLY`; `SQL_ATTR_CURSOR_SCROLLABLE` accepts only
`SQL_NONSCROLLABLE`; `SQL_ATTR_CURSOR_SENSITIVITY` accepts only
`SQL_SENSITIVITY_UNSPECIFIED`; a scrollable or sensitive request is `HYC00`.

`SQLFetchScroll` and `SQLExtendedFetch` are not exported, and
`docs/roadmap.md` lists scrollable fetch as out of scope. Applications and the
Windows Driver Manager probe the cursor surface through `SQLGetInfo`
(`SQL_SCROLL_OPTIONS`, `SQL_STATIC_CURSOR_ATTRIBUTES1/2`, and the other cursor
attribute bitmasks); the current driver answers `HYC00`, so an application
cannot discover or use a scrollable cursor even though the execute/fetch path
already delivers bounded rowsets.

The wire model is pull/unary: the host sends `FetchRequest { connection_id,
statement_id, max_rows }` only when its buffered page reports `has_more`, and
the sidecar answers with the next bounded `Page`. The sidecar owns the cursor
state keyed by `(connection_id, statement_id)`. Any scrollable design has to
answer one question: does the host buffer the result set so it can move
backward, or does the sidecar expose a positionable snapshot?

This ADR settles that question, the supported cursor types, the orientation
rules, the ODBC 2.x entrypoint contract, the attribute interactions, the
`SQLGetInfo` values, the row status semantics, and the memory bounds. It is the
frozen design for the Phase 9 spec and implementation tasks.

## Decisions

### 1. Supported cursor types: forward-only (default) and static

The driver supports exactly two cursor types:

- **Forward-only** (`SQL_CURSOR_FORWARD_ONLY`, the default). It is
  non-scrollable and keeps the current `SQLFetch` behavior.
- **Static** (`SQL_CURSOR_STATIC`). It is an insensitive, read-only snapshot:
  membership, order, and values are fixed when the cursor opens. It is
  scrollable in every non-bookmark orientation.

`SQL_CURSOR_KEYSET_DRIVEN` and `SQL_CURSOR_DYNAMIC` are not implemented. A
request for either is substituted with `SQL_CURSOR_STATIC` when the connected
sidecar supports static cursors, and with `SQL_CURSOR_FORWARD_ONLY` otherwise,
returning `SQL_SUCCESS_WITH_INFO`/`01S02` (the reference's substitution rule:
keyset-driven substitutes a static cursor; dynamic/mixed substitutes a
keyset-driven or static cursor). `SQL_ATTR_KEYSET_SIZE` accepts only `0`; a
positive value is substituted with `0` and `01S02`, because no keyset exists.

A static cursor is insensitive by definition
([ODBC Static Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-static-cursors?view=sql-server-ver17)),
so the supported sensitivity is `SQL_SENSITIVITY_INSENSITIVE`. The supported
concurrency is `SQL_CONCUR_READ_ONLY`, plus `SQL_CONCUR_LOCK` when the sidecar
supports positioned updates (decision 13). `SQL_SENSITIVITY_SENSITIVE` is not
supported (`HYC00` for a direct sensitivity set). Static cursors do not detect
other applications' changes, so the row status array never reports
`SQL_ROW_ADDED`; `SQL_ROW_UPDATED` and `SQL_ROW_DELETED` come only from the
application's own `SQLSetPos` calls.

Bookmarks are supported on a static cursor by decision 12; positioned updates
by decision 13. `SQL_FETCH_BOOKMARK` with bookmarks off is `HY106`.
`SQLBulkOperations` stays out of scope.

### 2. Cursor attributes and their implicit consistency

`SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_CURSOR_SCROLLABLE`,
`SQL_ATTR_CURSOR_SENSITIVITY`, and `SQL_ATTR_CONCURRENCY` are one consistent
set, following the reference's
[Cursor Characteristics and Cursor Type](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/cursor-characteristics-and-cursor-type?view=sql-server-ver17)
rules:

| Application sets | Driver also sets |
|---|---|
| `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_FORWARD_ONLY` | `SQL_ATTR_CURSOR_SCROLLABLE = SQL_NONSCROLLABLE` |
| `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC` | `SQL_ATTR_CURSOR_SCROLLABLE = SQL_SCROLLABLE`; `SQL_ATTR_CURSOR_SENSITIVITY = SQL_SENSITIVITY_INSENSITIVE` (concurrency is read-only) |
| `SQL_ATTR_CURSOR_SCROLLABLE = SQL_NONSCROLLABLE` | `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_FORWARD_ONLY` |
| `SQL_ATTR_CURSOR_SCROLLABLE = SQL_SCROLLABLE` | `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC` (this driver's only scrollable type) |
| `SQL_ATTR_CURSOR_SENSITIVITY = SQL_SENSITIVITY_INSENSITIVE` | `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC`; `SQL_ATTR_CONCURRENCY = SQL_CONCUR_READ_ONLY` |
| `SQL_ATTR_CONCURRENCY = SQL_CONCUR_READ_ONLY` | `SQL_ATTR_CURSOR_SENSITIVITY = SQL_SENSITIVITY_INSENSITIVE` |

The effective values are read back with `SQLGetStmtAttr` and are snapshotted
into the result set when the cursor opens. A later attribute change affects
only the next cursor.

The capability is per environment, not per driver build. If the connected
sidecar does not advertise `supports_static_cursor`,
`SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_STATIC` is substituted with
`SQL_CURSOR_FORWARD_ONLY` and returns `SQL_SUCCESS_WITH_INFO`/`01S02`
(`SQL_ATTR_CURSOR_TYPE` is one of the reference's substitutable attributes).
`SQL_ATTR_CURSOR_SCROLLABLE = SQL_SCROLLABLE` and
`SQL_ATTR_CURSOR_SENSITIVITY = SQL_SENSITIVITY_INSENSITIVE` are valid values
the environment cannot provide, so they return `SQL_ERROR`/`HYC00`; the
reference's `01S02` substitution list does not include those two attributes.
The application reads the effective value back.

`SQL_ATTR_CONCURRENCY` follows the reference's ordered substitution. This
driver supports only `SQL_CONCUR_READ_ONLY` (decision 1's static cursor is
read-only by definition), so the reference's alternatives are themselves
unavailable: `SQL_CONCUR_VALUES` substitutes `SQL_CONCUR_ROWVER` and vice
versa, and `SQL_CONCUR_LOCK` substitutes `SQL_CONCUR_ROWVER` or
`SQL_CONCUR_VALUES`, but none of those can be provided. The driver therefore
falls back to the only concurrency it supports: a set of `VALUES`, `ROWVER`,
or `LOCK` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and reads back read-only.
The reference names the ordered alternatives and requires "a different
concurrency" when the requested one is unsupported; it does not name a value
for the case where no ordered alternative is supported, so read-only is the
driver-defined fallback under that general rule. This is not a deviation from
the reference; the SQLSRV32 capture's native acceptance of `VALUES` and
`LOCK` is the documented capture deviation (`docs/deferred.md`).

State gates follow the reference:

- On an open cursor, setting `SQL_ATTR_CURSOR_TYPE`, `SQL_ATTR_CONCURRENCY`,
  `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS` is
  `SQL_ERROR`/`24000`.
- On a prepared statement, setting any of those four is `SQL_ERROR`/`HY011`.
- `SQL_ATTR_CURSOR_SCROLLABLE`, `SQL_ATTR_CURSOR_SENSITIVITY`, and
  `SQL_ATTR_KEYSET_SIZE` are accepted at any time before the next execute. On
  an open cursor they change only the next cursor; the open cursor keeps its
  snapshot. Their implicit change to `SQL_ATTR_CURSOR_TYPE` is driver-internal
  and does not count as an application set of the type attribute.
- `SQL_ATTR_MAX_ROWS` reports `SQL_SUCCESS_WITH_INFO`/`01S02` when set on an
  open cursor. The open cursor keeps the limit it was installed with and
  `SQLGetStmtAttr` reports that effective limit until the cursor closes; the
  requested value is then restored and applies to later result sets.

The reference makes an `01S02` substitute valid only until the cursor closes,
then reverts the attribute to its previous value. The statement-attribute
store tracks the requested and effective values for `SQL_ATTR_CURSOR_TYPE`,
`SQL_ATTR_CONCURRENCY`, `SQL_ATTR_MAX_ROWS`, and `SQL_ATTR_KEYSET_SIZE` and
restores the requested value when the cursor closes (`SQLCloseCursor` or
`SQLFreeStmt(SQL_CLOSE)`). Those four are host-owned precisely because the
host observes its own cursor close; a sidecar cannot. Every attribute whose
`01S02` substitute this driver performs is therefore restored by the host.

### 3. Wire model: a sidecar-owned static snapshot with position-addressed pages

The sidecar owns the static snapshot. At execute it materializes the result
set (bounded by the row limit, decision 9), keeps it for the cursor's lifetime,
and answers position-addressed page requests. The host resolves ODBC
orientation semantics; the sidecar only slices the snapshot. This keeps ODBC
cursor rules in the host and keeps the sidecar a data adapter, and it keeps the
host's memory bounded to one page.

Additive protocol version 1 changes:

```proto
message ExecuteRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    uint32 max_rows = 3;       // page size
    repeated Parameter parameters = 4;
    bool static_cursor = 5;    // materialize a static snapshot
    uint64 row_limit = 6;      // SQL_ATTR_MAX_ROWS; 0 = unlimited
}

message ExecDirectRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    string query = 3;
    uint32 max_rows = 4;       // page size
    repeated Parameter parameters = 5;
    bool static_cursor = 6;
    uint64 row_limit = 7;
}

message FetchRequest {
    uint64 connection_id = 1;
    uint64 statement_id = 2;
    uint32 max_rows = 3;       // page size
    uint64 start_row = 4;      // 1-based absolute row; 0 = next page
    uint64 bookmark = 5;       // nonzero = bookmark-positioned fetch (decision 12)
    int64 bookmark_offset = 6; // FetchOffset added to the bookmark row
}

message Row {
    repeated Cell cells = 1;
    uint64 bookmark = 2;       // stable row id in the static snapshot; 0 = none
}

message Page {
    repeated Row rows = 1;
    bool has_more = 2;
    uint64 first_row = 3;      // 1-based row number of rows[0]; for an empty
                               // page the row where it would start; 0 = not reported
    uint64 row_count = 4;      // total snapshot rows; 0 = unknown/forward-only
}

message HelloRequest {
    // ... existing fields 1-9 ...
    bool supports_static_cursor = 6;
    bool supports_bookmarks = 10; // the host can send bookmark fields
}

message HelloResponse {
    // ... existing fields 1-9 ...
    bool supports_static_cursor = 6;
    bool supports_bookmarks = 10; // the sidecar serves Row.bookmark and
                                  // bookmark-positioned fetches
}
```

- `static_cursor = true` asks the sidecar to materialize a static snapshot at
  execute. `row_limit` carries the effective `SQL_ATTR_MAX_ROWS` so the
  sidecar can bound the snapshot instead of materializing rows the application
  will never see. The host still trims defensively; a sidecar that ignores
  `row_limit` cannot make the host return more rows than the limit.
- The execute reply's `Page` carries `row_count` (the snapshot's row count after
  `row_limit`) for a static cursor, and `first_row = 1` when the snapshot is
  non-empty (`0` otherwise). The host records `row_count`, clamped to
  `row_limit` when it is nonzero, as `LastResultRow` for orientation
  resolution. For a forward-only cursor both fields are `0` and the host keeps
  its current sequential model.
- A `FetchRequest` with `start_row = 0` is the existing "next page" request. A
  static cursor always sends `start_row >= 1`; the sidecar returns the rows
  starting at that absolute row (ascending), or an empty page when `start_row`
  is past the end. `first_row` echoes the start of the returned page; for an
  empty page it echoes the requested `start_row` (which may be
  `row_count + 1`). `row_count` is repeated.
- For a static cursor, `has_more` is true only when the page is non-empty and
  `first_row + rows.len() - 1 < row_count`; an empty page has
  `has_more = false`. The host treats `row_count` as authoritative and never
  evaluates the formula for an empty page.
- Catalog functions and `SQLGetTypeInfo` produce materialized result sets
  already. Their catalog cursors answer `start_row` without a new request
  field: the first catalog reply sets `row_count`, and a later `fetch` with
  `start_row` slices the same list. A static cursor model therefore applies to
  every result set the statement installs, not only to query execution.
- Capability negotiation is a hello bit, not a version bump. The host sends
  `static_cursor = true` or `start_row > 0` only when the sidecar advertised
  `supports_static_cursor`. A sidecar that does not advertise it stays
  forward-only and never sees the new semantics; the host's cursor attributes
  substitute per decision 2.

### 4. Orientation resolution stays in the host

`SQLFetchScroll` and `SQLExtendedFetch` share one positioning engine. The host
keeps, per open cursor:

- `curr_rowset_start`: the first row of the current rowset, or a *before
  start* / *after end* state;
- `last_result_row`: the static snapshot's row count (`row_count`), unknown
  for forward-only;
- `previous_rowset_size`: the rowset size used by the previous fetch, for the
  NEXT rule;
- `fetch_mode`: none, `SQLFetch`/`SQLFetchScroll`, or `SQLExtendedFetch`.

The engine applies the reference's
[cursor positioning rules](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)
verbatim. With `C` = current rowset start, `R` = the rowset size, `L` = the
last result row, and `O` = the fetch offset:

| Orientation | New rowset start |
|---|---|
| `SQL_FETCH_NEXT` | before start → `1`; `C + R_prev <= L` → `C + R_prev`; otherwise after end. `R_prev` is the previous fetch's rowset size; the new rowset returns up to the new size. |
| `SQL_FETCH_PRIOR` | before start or `C = 1` → before start; `1 < C <= R` → `1` with `01S06`; `C > R` → `C - R`; after end and `L < R` → `1` with `01S06`; after end and `L >= R` → `L - R + 1`. |
| `SQL_FETCH_RELATIVE O` | before start with `O > 0`, or after end with `O < 0` → resolve as `SQL_FETCH_ABSOLUTE O`; before start with `O <= 0`, or `C = 1` with `O < 0` → before start; `C + O < 1` with `|O| > R` → before start; `C + O < 1` with `|O| <= R` → `1` with `01S06`; `1 <= C + O <= L` → `C + O`; `C + O > L`, or after end with `O >= 0` → after end. |
| `SQL_FETCH_ABSOLUTE O` | `O < 0` and `|O| <= L` → `L + O + 1`; `O < 0`, `|O| > L`, and `|O| > R` → before start; `O < 0`, `|O| > L`, and `|O| <= R` → `1` with `01S06`; `O = 0` → before start; `1 <= O <= L` → `O`; `O > L` → after end. |
| `SQL_FETCH_FIRST` | `1`. |
| `SQL_FETCH_LAST` | `R <= L` → `L - R + 1`; otherwise `1`. |
| `SQL_FETCH_BOOKMARK` | BookmarkRow is the position of the row named by `SQL_ATTR_FETCH_BOOKMARK_PTR`; the new rowset start is BookmarkRow + O. BookmarkRow + O < 1 is before start, `1 <= BookmarkRow + O <= L` starts there, and BookmarkRow + O > L is after end (decision 12). With bookmarks off, `HY106`. |

A before-start or after-end result returns `SQL_NO_DATA`, writes `0` to the
rows-fetched buffer (when set), and leaves the row status array undefined (the
host does not write it). A fetch that overlaps the start returns the rowset
from row 1 with `SQL_SUCCESS_WITH_INFO`/`01S06`. After a successful fetch the
current row is the **first row of the new rowset**, so `SQL_ATTR_ROW_NUMBER`
reports `curr_rowset_start` and `0` before the start or after the end.

The host requests the page starting at the resolved start row and consumes
rows in ascending order. A rowset larger than `PAGE_SIZE` requests successive
pages (`start_row = first_row + rows.len()`); it never requests a page before
the resolved start.

`SQLFetch` shares the positioning engine and is equivalent to
`SQLFetchScroll(SQL_FETCH_NEXT)` for a cursor that is open, so the two can be
mixed. (The existing `SQLFetch` conflation of `HY010` and `24000` is a separate
deferred fix and is not copied into the new entrypoints.) A forward-only cursor
rejects every non-NEXT orientation with `SQL_ERROR`/`HY106`; a non-scrollable
cursor does the same. A stale or bogus handle is `SQL_INVALID_HANDLE`.

### 5. Rowset, status, and rows-fetched semantics

`SQLFetchScroll` uses the same rowset model as `SQLFetch`:

- `SQL_ATTR_ROW_ARRAY_SIZE` is the rowset size (default 1). A rowset that
  overlaps the end returns a partial rowset; the data buffers for the remaining
  elements are untouched and their status entries are `SQL_ROW_NOROW`.
- `SQL_ATTR_ROW_STATUS_PTR` is optional. When set, it receives one status per
  rowset element: `SQL_ROW_SUCCESS`, `SQL_ROW_SUCCESS_WITH_INFO` (a per-row
  warning), `SQL_ROW_ERROR` (a per-row error), or `SQL_ROW_NOROW` (past the
  end). A static cursor never reports `SQL_ROW_UPDATED`/`DELETED`/`ADDED`.
- `SQL_ATTR_ROWS_FETCHED_PTR` is optional. It receives the number of rows
  actually fetched, including error rows and excluding `SQL_ROW_NOROW`; on
  `SQL_NO_DATA` it receives `0`.
- `SQL_ATTR_ROW_BIND_TYPE` and `SQL_ATTR_ROW_BIND_OFFSET_PTR` apply exactly as
  they do for `SQLFetch`: column-wise and row-wise binding, with the bind
  offset applied to every row.
- `SQLGetData` on a block rowset follows the reference's split: a forward-only
  cursor with rowset size greater than 1 is `HY109`; a scrollable cursor with
  rowset size greater than 1 reads the positioned row (decision 15). With
  rowset size 1 it reads the positioned row as today.
- `SQL_ATTR_RETRIEVE_DATA` is honored. `SQL_RD_ON` (the default) retrieves and
  writes bound columns as before. `SQL_RD_OFF` positions the cursor and writes
  the row status, rows-fetched, and `SQL_ATTR_ROW_NUMBER` outputs without
  writing bound columns or posting per-row conversion diagnostics; the fetch
  still consumes the row. `SQLGetData` still reads the positioned row: the
  reference suppresses retrieval by the fetch entrypoints only and defines no
  error for a read on a `SQL_RD_OFF` row.

Return codes for `SQLFetchScroll`:

- a successful rowset is `SQL_SUCCESS`;
- a per-row warning, or a start-overlap `01S06`, is `SQL_SUCCESS_WITH_INFO`;
- a per-row error is `SQL_SUCCESS_WITH_INFO` unless every real row in the
  rowset errored, in which case it is `SQL_ERROR` (a rowset of size 1 with an
  error is `SQL_ERROR`);
- `SQL_NO_DATA` is the before-start/after-end result;
- `24000` is an executed statement with no result set; `HY010` is a statement
  that was not executed. The existing `SQLFetch` conflation of those two is a
  separate deferred item and is not copied into the new entrypoints.

### 6. SQLFetchScroll entrypoint

`SQLFetchScroll` is exported with the reference signature:

```c
SQLRETURN SQLFetchScroll(
    SQLHSTMT    StatementHandle,
    SQLSMALLINT FetchOrientation,
    SQLLEN      FetchOffset);
```

- It has no wide form: it takes no character arguments.
- It requires an open cursor (`HY010` when not executed, `24000` when executed
  without a result set) and is otherwise host-local plus the `FetchRequest`
  page round trip.
- It follows the reference's SQLSTATEs for the fetch path: `01S06`, `01S07`,
  `01004`, `07006`, `07009`, `08S01`, `22002`, `22003`, `22007`, `22018`,
  `24000`, `HY000`, `HY001`, `HY010`, `HY090`, `HY106`, `HY111`, and `HYC00`.
  The reference also lists `22012`/`22015` (division by zero and interval
  overflow); they cannot occur because expressions and interval C types are
  not implemented. `HYT00`/`HYT01` cannot occur because query and connection
  timeouts are not enforced. `HY106` covers an invalid orientation, a non-NEXT
  orientation on a forward-only or non-scrollable cursor, `SQL_FETCH_BOOKMARK`
  with bookmarks off, and `SQL_FETCH_RESUME`; `HY111` covers a null or invalid
  bookmark (decision 12).
- It writes `SQL_ATTR_ROW_STATUS_PTR` and `SQL_ATTR_ROWS_FETCHED_PTR` when
  those attributes are set; a null pointer writes nothing.
- It does not return `01S01`; that is an ODBC 2.x `SQLExtendedFetch` quirk.

### 7. SQLExtendedFetch ODBC 2.x contract

`SQLExtendedFetch` is exported with the ODBC 2.x signature for direct-FFI
callers (the Windows Driver Manager maps a 3.x application's
`SQLFetchScroll` to it for a 2.x driver, but a direct caller uses it
directly):

```c
SQLRETURN SQLExtendedFetch(
    SQLHSTMT        StatementHandle,
    SQLUSMALLINT    FetchOrientation,
    SQLLEN          FetchOffset,
    SQLULEN        *RowCountPtr,
    SQLUSMALLINT   *RowStatusArray);
```

- It uses the same positioning engine as `SQLFetchScroll`, with the reference's
  2.x differences:
  - **Rowset size.** It reads the ARD array size. `SQLSetStmtAttr` and
    `SQLGetStmtAttr` accept the ODBC 2.x `SQL_ROWSET_SIZE` attribute as an
    alias for `SQL_ATTR_ROW_ARRAY_SIZE`, storing the same ARD header. The
    Driver Manager maps a 2.x `SQLSetStmtOption` call to `SQLSetStmtAttr` with
    the option value passed through, so accepting the alias is what makes a
    2.x application's `SQL_ROWSET_SIZE` work with `SQLExtendedFetch`; a
    direct-FFI caller may set either the alias or the 3.x attribute. The
    literal `SQLSetStmtOption` entrypoint stays unexported.
  - **Output buffers.** The number of rows fetched goes to `*RowCountPtr` and
    the row statuses go to `RowStatusArray`; the statement attributes
    `SQL_ATTR_ROWS_FETCHED_PTR` and `SQL_ATTR_ROW_STATUS_PTR` are **not**
    written by this entrypoint. A null `RowCountPtr` writes nothing; a null
    `RowStatusArray` writes nothing (the reference leaves that case undefined;
    the driver chooses the safe behavior).
  - **Bind offset.** `SQL_ATTR_ROW_BIND_OFFSET_PTR` is ignored, as the
    reference requires for `SQLExtendedFetch`; row-wise binding
    (`SQL_ATTR_ROW_BIND_TYPE`) still applies.
  - **Bookmarks.** `FetchOffset` is a fixed-length (4-byte) bookmark for
    `SQL_FETCH_BOOKMARK`, not an offset from a bookmark; the driver reads the
    bookmark from the argument, not from `SQL_ATTR_FETCH_BOOKMARK_PTR`. With
    bookmarks off it is `HY106`; an invalid bookmark is `HY111` (decision 12).
    `SQL_FETCH_RESUME` and any other unknown orientation are `HY106`.
  - **Error handling.** A per-row warning sets the row status to
    `SQL_ROW_SUCCESS`, not `SQL_ROW_SUCCESS_WITH_INFO`. If every real row in
    the rowset errors, the return code is `SQL_SUCCESS_WITH_INFO`, not
    `SQL_ERROR`. When a row produces a warning or error, the first diagnostic
    record for that row's group is `01S01` (Error in row), followed by the
    row's detail records; the diagnostic sink already retains multiple
    records.
  - **Mixing.** `SQLExtendedFetch` cannot be mixed with `SQLFetch` or
    `SQLFetchScroll`. After a cursor has been positioned by `SQLExtendedFetch`,
    `SQLFetch`/`SQLFetchScroll` are `HY010` until the cursor is closed; after a
    cursor has been positioned by `SQLFetch`/`SQLFetchScroll`,
    `SQLExtendedFetch` is `HY010`.
- `SQLExtendedFetch` has no wide form.
- The 2.x entrypoint keeps the 3.x cursor model internally; it is not a second
  cursor implementation.

### 8. SQLGetInfo values

`SQLGetInfo` reports the connected environment's cursor capability, not the
driver build's maximum. The capability is captured from the environment's
`hello` handshake at allocation; the values are host-local (no sidecar round
trip), like the other host-owned information types.

| InfoType | Value |
|---|---|
| `SQL_SCROLL_OPTIONS` | `SQL_SO_FORWARD_ONLY`, plus `SQL_SO_STATIC` when the sidecar supports static cursors |
| `SQL_SCROLL_CONCURRENCY` (ODBC 2.x) | `SQL_SCCO_READ_ONLY` |
| `SQL_ROW_UPDATES` | `"N"` |
| `SQL_FETCH_DIRECTION` (ODBC 2.x) | `SQL_FD_FETCH_NEXT`, plus `SQL_FD_FETCH_FIRST \| SQL_FD_FETCH_LAST \| SQL_FD_FETCH_PRIOR \| SQL_FD_FETCH_ABSOLUTE \| SQL_FD_FETCH_RELATIVE` when static is supported, plus `SQL_FD_FETCH_BOOKMARK` when the sidecar also supports bookmarks; never `SQL_FD_FETCH_RESUME` |
| `SQL_BOOKMARK_PERSISTENCE` | `0` (bookmarks are valid only while the snapshot cursor is open; they do not survive close, transaction, update/delete, or another statement) |
| `SQL_STATIC_SENSITIVITY` (ODBC 2.x) | `0` (the driver detects no static-cursor additions, deletions, or updates) |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1` | `SQL_CA1_NEXT` |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` | `SQL_CA2_READ_ONLY_CONCURRENCY \| SQL_CA2_MAX_ROWS_SELECT \| SQL_CA2_MAX_ROWS_CATALOG` |
| `SQL_STATIC_CURSOR_ATTRIBUTES1` | `0L` without static support; otherwise `SQL_CA1_NEXT \| SQL_CA1_ABSOLUTE \| SQL_CA1_RELATIVE`, plus `SQL_CA1_BOOKMARK` when the sidecar also supports bookmarks |
| `SQL_STATIC_CURSOR_ATTRIBUTES2` | `0L` without static support; otherwise `SQL_CA2_READ_ONLY_CONCURRENCY \| SQL_CA2_MAX_ROWS_SELECT \| SQL_CA2_MAX_ROWS_CATALOG \| SQL_CA2_CRC_EXACT` |
| `SQL_KEYSET_CURSOR_ATTRIBUTES1`, `SQL_KEYSET_CURSOR_ATTRIBUTES2` | `0L` |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES1`, `SQL_DYNAMIC_CURSOR_ATTRIBUTES2` | `0L` |
| `SQL_CURSOR_COMMIT_BEHAVIOR` | `SQL_CB_PRESERVE` (`SQLEndTran` is an autocommit no-op; the cursor survives) |
| `SQL_CURSOR_ROLLBACK_BEHAVIOR` | `SQL_CB_PRESERVE` |

No select-for-update, bulk, sensitivity, or simulate bits are set. The
position, refresh, update, delete, and lock bits are set only when the sidecar
advertises `supports_set_pos` (decision 13); otherwise they stay clear.
The static cursor sets `SQL_CA2_CRC_EXACT` because its snapshot knows the exact
row count; `SQL_CA2_CRC_APPROXIMATE` stays clear everywhere. The bookmark bits
are set only when the sidecar advertised `supports_bookmarks`.
`SQL_CA1_ABSOLUTE` covers `FIRST`/`LAST`/`ABSOLUTE`;
`SQL_CA1_RELATIVE` covers `PRIOR`/`RELATIVE`. The reference's fallback rule for
an inapplicable information type is `0L` for a bitmask, so an unsupported
cursor type reports `0L` rather than `HYC00`.

The deprecated ODBC 2.x `SQL_FETCH_DIRECTION` and `SQL_STATIC_SENSITIVITY`
information types are answered for 2.x applications, consistently with
`SQL_SCROLL_OPTIONS` and the static cursor's insensitivity.

`SQL_GETDATA_EXTENSIONS` is `SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
SQL_GD_BLOCK` (7); decision 15 adds `SQL_GD_BLOCK` and the scrollable
block-rowset `SQLGetData` contract.

### 9. Memory bounds and failure

- **Host.** The host retains one `Page` (at most `PAGE_SIZE` rows), the current
  rowset's first row for `SQLGetData`, and the per-row outcomes needed for the
  return code. It does not buffer the whole rowset as owned rows and does not
  keep previous pages; it writes each row into the application's bound
  buffers as pages arrive. A scrollable cursor therefore costs the host O(one
  page), not O(result set).
- **Sidecar.** The static snapshot is the only full-result retention, and it
  lives in the sidecar. `row_limit` (the effective `SQL_ATTR_MAX_ROWS`) bounds
  it when nonzero. With no limit, the sidecar's own configured cap applies; a
  sidecar that cannot retain the snapshot returns `SQL_ERROR`/`HY001` (memory
  allocation error) at execute, and the host surfaces it. A sidecar that cannot
  materialize a particular query at all may return `HYC00`.
- **Snapshot lifetime.** At most one snapshot exists per statement. It is
  replaced by the next execute or prepare and released by `free_stmt`,
  `free_connect`, or `free_env`. The D17 `free_cursor` close release also
  releases it eagerly on `SQLCloseCursor` and `SQLFreeStmt(SQL_CLOSE)`
  (2026-12-11, task `2-sql-close-cursor-release-sidecar`); a close with no
  open cursor sends nothing.
- **Frames.** `PAGE_SIZE` bounds each page and the 64 MiB frame cap bounds each
  message. `SQL_ATTR_ROW_ARRAY_SIZE` is the application's buffer contract; the
  host does not allocate a rowset-sized owned buffer.

### 10. Deferred

Recorded in `docs/deferred.md`; none is required for the queued Phase 9 slices:

- Keyset-driven, dynamic, and mixed cursors, row identity/versions, and live
  change detection.
- The bookmark descriptor record: resolved by decision 14 (task
  `9-bookmark-descriptor-record`). Column 0 in the IRD and record 0 in an
  implicit or explicitly allocated application descriptor are implemented
  host-locally; the bookmark length stays the fixed protocol value of 8 bytes
  (decision 12).
- Bulk operations (`SQLBulkOperations`, `SQL_ADD`, `SQL_ATTR_ROW_OPERATION_PTR`)
  and the `RowNumber = 0` multirow form; positioned update/delete/refresh is
  decision 13.
- Static-cursor detection of its own updates/deletes/inserts
  (`SQL_CA2_SENSITIVITY_*`).
- Per-row diagnostic record ordering beyond the required `01S01` first record;
  the diagnostic sink caps retained records at 16.
- Eager release of the sidecar snapshot on `SQLCloseCursor`/`SQLFreeStmt(
  SQL_CLOSE)` — resolved (2026-12-11, task
  `2-sql-close-cursor-release-sidecar`) by the `free_cursor` release.
- The literal `SQLSetStmtOption`/`SQLSetScrollOptions` 2.x entrypoints; the
  Driver Manager maps `SQLSetStmtOption` to `SQLSetStmtAttr`, which accepts the
  `SQL_ROWSET_SIZE` alias for `SQL_ATTR_ROW_ARRAY_SIZE`.
- Sensitive/updatable cursor semantics and `SQL_ATTR_SIMULATE_CURSOR`.

### 11. Roadmap amendment

`docs/roadmap.md` changes:

- The "Explicitly out of scope / future" bullet keeps `SQLBulkOperations`
  deferred; `SQLSetPos` lands with decision 13. Scrollable fetch
  (`SQLFetchScroll`, `SQLExtendedFetch`) moves to Phase 9. Bookmarks moved from
  out of scope to decision 12 (task `9-cursor-bookmarks`).
- The ledger gains a Phase 9 row pointing at this ADR and the queued slices.
- `docs/odbc-support.md` records `SQLFetchScroll` and `SQLExtendedFetch` as
  designed but not yet exported, and notes that `SQLFetch` stays the
  forward-only default.
- `README.md` links this ADR from the documentation list.

### 12. Bookmarks (amends decisions 1, 3, 4, 6-8)

Bookmarks are supported on a static (scrollable) cursor only. They identify a
row within the open snapshot; the capability is per environment and requires
both `supports_static_cursor` and the new `supports_bookmarks` hello bit.

**Attribute.** `SQL_ATTR_USE_BOOKMARKS` becomes host-owned (it shapes the
result set and the fetch path) and accepts `SQL_UB_OFF` (0, default),
`SQL_UB_FIXED`/`SQL_UB_ON` (1), and `SQL_UB_VARIABLE` (2; the ODBC 3.x mode).
Any other value is `HY024`; a non-OFF value when the sidecar does not advertise
bookmark support is `HYC00`. The open-cursor `24000` and prepared-statement
`HY011` gates are unchanged, and the effective value is snapshotted into the
result set when the cursor opens. `SQL_ATTR_FETCH_BOOKMARK_PTR` becomes
host-owned and stores the application's pointer (default null); it is settable
at any time and read back as the pointer value.

**Identity and wire.** A bookmark is the row's 1-based position in the static
snapshot, carried as a `uint64`; it is stable for the cursor's lifetime and
invalid after the cursor closes. `Row.bookmark = 2` carries it (0 for a
forward-only row), and the sidecar sets it on every static-snapshot row. The
variable-length form is an 8-byte little-endian value (the protocol's maximum
bookmark length); the fixed-length form is the low 4 bytes little-endian.
`FetchRequest.bookmark = 5` and `bookmark_offset = 6` carry
`SQL_FETCH_BOOKMARK`; the sidecar positions at bookmark + offset and answers
with the page starting there. A bookmark outside `1..=row_count` on a static
snapshot is an `OperationResponse` `HY111` error; a target before the start is
an empty page with `first_row = 0`, and a target past the end is an empty page
with `first_row` past `row_count`. The host pre-checks the same range. A
host-local catalog result set resolves the bookmark from its buffered rows
without a request.

**Column 0.** `SQLBindCol(0)` requires bookmarks on and the C target that
matches the mode: `SQL_C_VARBOOKMARK` (`SQL_C_BINARY`) for
`SQL_UB_VARIABLE`, `SQL_C_BOOKMARK` (`SQL_C_ULONG`) for fixed. A mismatched
pair is `07006`; bookmarks off stays `07009`; a variable-mode `BufferLength`
other than 8 is `HY090`. The fetch writes the row's bookmark in the mode's
width with the indicator set to that width; a forward-only cursor has no
bookmark, so a bound column 0 receives `SQL_NULL_DATA`. `SQLGetData(0)` reads
the positioned row's bookmark with the mode's C target (a different target is
`HY003`; bookmarks off is `07009`). Column 0 is not part of `SQLNumResultCols`
or the IRD; the descriptor record stays deferred (decision 10).

**Fetching.** `SQLFetchScroll(SQL_FETCH_BOOKMARK, O)` reads the bookmark from
`SQL_ATTR_FETCH_BOOKMARK_PTR`; a null pointer, a zero bookmark, or one outside
the snapshot is `HY111`. With bookmarks off it is `HY106`; a forward-only or
non-scrollable cursor is `HY106`. The new rowset starts at BookmarkRow + O and
follows the decision 4 table. `SQLExtendedFetch(SQL_FETCH_BOOKMARK, O)` uses
`O` itself as the 4-byte fixed bookmark and ignores
`SQL_ATTR_FETCH_BOOKMARK_PTR`, as the 2.x entrypoint's reference requires;
`O` is not an offset from the bookmark.

### 13. Positioned update, delete, refresh, and position (amends decisions 1, 8, 10)

`SQLSetPos` supports `SQL_POSITION`, `SQL_REFRESH`, `SQL_UPDATE`, and
`SQL_DELETE` on an open static snapshot (task `9-sqlsetpos-positioned-updates`).
`SQL_ADD` and `SQLBulkOperations` stay separate; the multirow form
(`RowNumber = 0`) and `SQL_ATTR_ROW_OPERATION_PTR` stay deferred, as do
data-at-execution columns (`SQLPutData` for a column).

**Capability.** The hello exchange gains `supports_set_pos` (field 11) on both
`HelloRequest` and `HelloResponse`. The host sends a `SetPosRequest` only when
the sidecar advertised it; a sidecar without a static snapshot never receives
one. `SQLSetPos` is exported and reported by `SQLGetFunctions`
(`SQL_API_SQLSETPOS = 68`) regardless of the capability, because the reference
has the application probe the cursor-attribute bits.

**Concurrency.** `SQL_CONCUR_READ_ONLY` stays the default. With
`supports_set_pos`, a static cursor also accepts `SQL_CONCUR_LOCK`; a requested
`SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER` substitutes `SQL_CONCUR_LOCK` with
`01S02` (and still substitutes `SQL_CONCUR_READ_ONLY` without the capability).
The cursor remains insensitive: the snapshot is not re-read by a fetch, and no
optimistic row-version or value comparison is performed. `SQL_UPDATE` and
`SQL_DELETE` on an effective `SQL_CONCUR_READ_ONLY` cursor are `HY092`, per the
reference.

**Validation.** The reference leaves precedence open, so the host validates in
this fixed order:

1. The statement is not in an executed state with an open cursor: `HY010`.
2. An invalid `Operation` value or an unknown `LockType` value: `HY092`.
   `SQL_ADD` is `HYC00` (bulk is separate); `SQL_LOCK_EXCLUSIVE` and
   `SQL_LOCK_UNLOCK` are `HYC00` (unadvertised lock levels).
3. No rowset is positioned (the cursor is before the start or past the end):
   `24000`.
4. A forward-only cursor: `HY109` for every operation; it cannot be positioned
   within a rowset.
5. `RowNumber = 0`: `SQL_POSITION` is `HY109` (the reference is explicit); a
   multirow `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` is `HYC00` in this slice.
6. `RowNumber` greater than the rowset size: `HY107`.
7. The target row's status is `SQL_ROW_NOROW` or `SQL_ROW_DELETED` for
   `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE`: `HY109`, and the element becomes
   `SQL_ROW_ERROR`.
8. `SQL_UPDATE`/`SQL_DELETE` on effective `SQL_CONCUR_READ_ONLY`: `HY092`.
9. `SQL_REFRESH`/`SQL_UPDATE`/`SQL_DELETE` without `supports_set_pos`: `HYC00`.
10. For `SQL_UPDATE`, each bound column's length/indicator: `SQL_NULL_DATA`
    sends a null cell, `SQL_COLUMN_IGNORE` omits the column, and a data pointer
    with a negative length other than the special values (or a null data
    pointer with a nonzero length) is `HY090`; a data-at-execution length is
    `HYC00`. If every column is unbound or `SQL_COLUMN_IGNORE`: `21S02`.

**Status array.** `SQL_POSITION` leaves the element's value alone.
`SQL_REFRESH` sets it to `SQL_ROW_SUCCESS`; `SQL_UPDATE` to `SQL_ROW_UPDATED`;
`SQL_DELETE` to `SQL_ROW_DELETED`; every failed operation sets the element to
`SQL_ROW_ERROR` and posts `SQL_DIAG_ROW_NUMBER`. A null status pointer is not a
error. `RowNumber` positions the cursor on the target row for every operation
(so a following `SQLGetData` reads it). Single-row operations return
`SQL_SUCCESS` or `SQL_ERROR`; refresh truncation warnings (`01004`) and
fractional truncation (`01S07`) still return `SQL_SUCCESS_WITH_INFO`.

**Wire.** A new `Request.set_pos = 42` carries
`SetPosRequest { connection_id = 1, statement_id = 2, row_number = 3
(1-based absolute row in the static snapshot), operation = 4 (enum
`POSITION`/`REFRESH`/`UPDATE`/`DELETE`), lock_type = 5 (raw `SQL_LOCK_*`),
repeated SetPosValue values = 6 }`, where
`SetPosValue { column = 1 (1-based result column), value = 2 (Cell) }`.
`SQL_POSITION` never crosses the wire. The host maps `RowNumber` to the
snapshot row `rowset_first_row + RowNumber - 1` and sends the bound column
values for `SQL_UPDATE`. The reply is the existing `OperationResponse`: a
`REFRESH` reply carries a one-row `Page` (its `first_row` is the absolute row),
and an `UPDATE`/`DELETE` reply carries `affected_rows = 1`. A sidecar-side
failure carries `sql_state`/`error_message`, which the host maps and marks
`SQL_ROW_ERROR`; a row the sidecar no longer has is `HY109`. The sidecar
mutates its snapshot in place (an update changes the row's cells; a delete
tombstones it so a later refresh or fetch of it is `HY109`/not returned).

**Capabilities and attributes.** With `supports_set_pos`,
`SQL_STATIC_CURSOR_ATTRIBUTES1` adds `SQL_CA1_POS_POSITION |
SQL_CA1_POS_REFRESH | SQL_CA1_POS_UPDATE | SQL_CA1_POS_DELETE |
SQL_CA1_LOCK_NO_CHANGE`,
`SQL_STATIC_CURSOR_ATTRIBUTES2` adds `SQL_CA2_LOCK_CONCURRENCY`, and
`SQL_SCROLL_CONCURRENCY` adds `SQL_SCCO_LOCK`. (ODBC 3.5 has no
`SQL_CA2_UPDATEABLE`/`SQL_CA2_DELETEABLE` bit.) Forward-only and capability-less
static cursors keep their current bits. `SQLConnect`, `SQLGetFunctions`, the
export table, and the sample dispatchers gain the entrypoint; the Rust, C#, and
Java CSV backends implement `set_pos` over their in-memory snapshots.

**Deferred.** `SQL_ADD`/`SQLBulkOperations`, `RowNumber = 0` multirow with the
row-operation array, data-at-execution columns, optimistic concurrency
(`SQL_CONCUR_VALUES`/`SQL_CONCUR_ROWVER`), and position on a forward-only
cursor. Recorded in `docs/deferred.md`.

### 14. Bookmark descriptor record (amends decisions 10 and 12)

The bookmark descriptor record stays host-local and adds no wire field:
`Row.bookmark` (decision 12) already carries the value. Column 0 in the IRD
and record 0 in an implicit or explicitly allocated application descriptor are
one virtual record that never changes `SQL_DESC_COUNT` or
`SQLNumResultCols`: the reference says the ARD record count does not include a
bound bookmark column and the only way to unbind it is to null
`SQL_DESC_DATA_PTR`. APD and IPD record 0 stay `07009`, as does a negative
record; an IRD record write stays `HY016`.

**IRD column 0.** `SQLDescribeCol(0)`, `SQLColAttribute(0)`, and
`SQLGetDescField`/`SQLGetDescRec` on the IRD with `RecNumber` 0 describe the
bookmark column once the statement has a result set. The type follows the
effective `SQL_ATTR_USE_BOOKMARKS` mode: `SQL_BINARY` with `SQL_DESC_OCTET_LENGTH`
8 in variable mode, `SQL_INTEGER` with octet length 4 in fixed mode. The name
is empty and `SQL_DESC_UNNAMED` is `SQL_UNNAMED`; `SQL_DESC_NULLABLE` is
`SQL_NULLABLE`; precision/scale/display size are driver-defined (0/0/16
variable, 10/0/11 fixed). `SQLDescribeCol(0)` reports `ColumnSize` 8 (variable)
or 10 (fixed) and `DecimalDigits` 0. `SQLColAttribute(0)` defines
`SQL_DESC_TYPE` and `SQL_DESC_OCTET_LENGTH`; every other record field is
undefined and `SQL_DESC_COUNT` ignores `ColumnNumber`. With `SQL_UB_OFF`, a
column-0 describe/attribute (except `SQL_DESC_COUNT`) and an IRD record-0 read
are `07009`; an IRD read before an open cursor on a prepared or executed
statement is `SQL_NO_DATA`. `SQLNumResultCols` and the
`SQLBindCol(0)`/`SQLGetData(0)` return-code contract are unchanged.

**ARD record 0.** Record 0 on the implicit ARD and on an explicitly allocated
application descriptor is readable and writable. `SQLBindCol(0)` and record 0
are the same binding: the bind writes the target as `SQL_DESC_TYPE`/
`SQL_DESC_CONCISE_TYPE` (`SQL_C_VARBOOKMARK` = `SQL_C_BINARY` -2 variable,
`SQL_C_BOOKMARK` = `SQL_C_ULONG` -18 fixed), `SQL_DESC_OCTET_LENGTH` 8/4,
`SQL_DESC_DATA_PTR` as the data buffer, and both `SQL_DESC_INDICATOR_PTR` and
`SQL_DESC_OCTET_LENGTH_PTR` as the length/indicator buffer (SQLBindCol's
argument mapping). A direct `SQLSetDescField`/`SQLSetDescRec` record-0 write
sets those fields independently; a non-null `SQL_DESC_DATA_PTR` installs or
replaces the binding and a null one unbinds it, and `SQL_DESC_COUNT` never
changes. Writing record 0 while bookmarks are off is accepted and stored; the
fetch writes no column-0 cell while the effective mode is off, so a stored
record-0 data pointer becomes the fetch binding only when the cursor opens
with a non-off mode. `SQL_DESC_LENGTH`/precision/scale defaults on record 0
are driver-defined and reported from the written fields.

**Deferred.** The generic reference rule that setting the type after
`SQL_DESC_DATA_PTR` clears the data pointer and unbinds the record is
descriptor-wide behavior, not specific to the bookmark record, and is
unchanged. Recorded in `docs/deferred.md`.

### 15. Block SQLGetData on a scrollable rowset (amends decisions 5 and 8)

The reference's `SQL_GETDATA_EXTENSIONS` defines `SQL_GD_BLOCK` as "SQLGetData
can be called for an unbound column in any row in a block (where the rowset
size is greater than 1) of data after positioning to that row with SQLSetPos."
The `SQLGetData` reference also says `HYC00` for multiple rows in
`SQLFetchScroll` "does not apply to drivers that return the SQL_GD_BLOCK
bitmask", and keeps `HY109` for a forward-only cursor with rowset size greater
than one. Decision 5's `HYC00` for a scrollable block rowset was a consequence
of leaving `SQL_GD_BLOCK` unadvertised; this decision advertises it and
implements the contract.

**Advertised mask.** `SQLGetInfo(SQL_GETDATA_EXTENSIONS)` returns
`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER | SQL_GD_BLOCK` (7). The value is
host-local and connection-scoped like the other host-owned `SQLGetInfo` values.

**Scrollable block rowset.** With a static (scrollable) cursor and rowset size
greater than 1, `SQLGetData` reads the positioned row of the current rowset:
the first row of the rowset after a fetch, or the row named by
`SQLSetPos(SQL_POSITION, RowNumber)` after positioning (decision 13 already
positions the cursor on the target row). A partial rowset reads its first
fetched row. `SQL_ATTR_RETRIEVE_DATA = SQL_RD_OFF` does not change this: the
fetch suppresses bound-column retrieval only, and `SQLGetData` still reads the
positioned row. `SQLGetData(0)` reads the positioned row's bookmark in the
effective bookmark mode. The consumed-column, `SQL_NO_DATA`, `24000`, and
`07009` rules are unchanged. A forward-only cursor with rowset size greater
than 1 stays `HY109`; rowset size 1 is unchanged. No wire change.

## Alternatives considered

- **Host-side buffering with a bound.** The host would keep every page it has
  fetched and serve PRIOR/ABSOLUTE/LAST from that cache. Rejected: a static
  cursor's `LAST`, negative `ABSOLUTE`, and backward movement beyond the cache
  require either unbounded host memory or a re-scan that cannot guarantee a
  stable snapshot, and it duplicates the result set in the host, against the
  bounded-memory design.
- **Orientation and offset in the fetch request.** The sidecar would receive
  `SQL_FETCH_*` and apply the positioning rules. Rejected: it moves ODBC
  orientation, rowset, and status semantics into every sidecar and makes each
  implementation repeat the reference's tables; position-addressed pages keep
  the host authoritative and the sidecar a simple slice.
- **Keyset/dynamic cursors in this ADR.** Rejected for v1: they need row
  identity or versions, delete/update detection, and a live re-fetch contract
  that neither the wire nor the CSV samples have.
- **Static as the default cursor.** Rejected: the reference's default is
  forward-only, and the existing `SQLFetch` path is forward-only; scrollable
  support is opt-in through the cursor attributes.
- **Returning the whole snapshot in one page.** Rejected: it defeats the
  bounded page/frame design and the pull model.
- **Reporting the driver build's maximum in `SQLGetInfo`.** Rejected: an
  application would see static support from a sidecar that cannot materialize
  it. The value is connection-scoped to the connected sidecar.
- **A `PROTOCOL_VERSION = 2` bump.** Rejected: the additions are new optional
  fields and one capability bit, and a sidecar that does not advertise the
  capability never receives the new shape, exactly like ADR 0009's additions.

## Consequences and risks

- The wire additions are additive and capability-gated. Existing pipe and gRPC
  configurations, sidecars, and samples are unaffected until they advertise
  `supports_static_cursor`.
- A sidecar that wants scrollable cursors must materialize a snapshot and honor
  `start_row`; the CSV samples already hold their query rows in memory, so
  they can implement it without a new storage layer. A sidecar with a
  streaming backend must spool, cap, or decline static support.
- `SQLGetInfo` becomes capability-dependent: the same DLL reports different
  scroll options for different sidecars. That is the truthful answer, but it
  means the test harness must cover both capability states.
- `SQLFetchScroll` and `SQLExtendedFetch` add exports, `SQLGetFunctions` ids,
  export-table checks, and conformance coverage. `SQLFetch` and
  `SQLFetchScroll` may be mixed; `SQLExtendedFetch` cannot be mixed with
  either, so the cursor gains a fetch-mode state.
- Static cursors are insensitive; positioned updates exist only when the
  sidecar advertises `supports_set_pos`, and only at `SQL_CONCUR_LOCK` or as
  `SQL_POSITION`. Applications that need keyset/dynamic behavior, optimistic
  concurrency, or bulk operations remain unsupported and are told so through
  `SQLGetInfo` and the SQLSTATEs.
- The sidecar now retains one snapshot per statement. The row limit bounds it
  when the application sets one; otherwise the sidecar's cap and `HY001` are
  the backstop. The snapshot is released on the next execute, prepare,
  `free_stmt`, `free_connect`, or `free_env`.
- The ODBC 2.x error quirks (`01S01`, `SUCCESS_WITH_INFO` when every row
  errors, `SQL_ROW_SUCCESS` for per-row warnings) apply only to
  `SQLExtendedFetch`; `SQLFetchScroll` keeps the 3.x rules.
- `PROTOCOL_VERSION = 1` and the pipe frame format are unchanged.

## References

- ODBC Programmer's Reference, `SQLSetPos` (operations, row/lock validation,
  row status, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLFetchScroll` (orientations, positioning
  rules, rowset and status behavior, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLExtendedFetch` (ODBC 2.x signature, rowset
  size, output buffers, error-handling differences, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlextendedfetch-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLFetch` (row status array, rows-fetched
  buffer, partial rowsets, error handling):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLSetStmtAttr` (cursor type, scrollability,
  sensitivity, rowset attributes, substitution and state rules):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLGetInfo` (`SQL_SCROLL_OPTIONS`,
  `SQL_SCROLL_CONCURRENCY`, `SQL_ROW_UPDATES`, the cursor-attribute bitmasks,
  and the unsupported-value fallback):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17
- ODBC Programmer's Reference, Cursor Characteristics and Cursor Type
  (implicit consistency among the four cursor attributes):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/cursor-characteristics-and-cursor-type?view=sql-server-ver17
- ODBC Programmer's Reference, ODBC Static Cursors (membership, order, values,
  read-only/insensitive behavior):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-static-cursors?view=sql-server-ver17
- ODBC Programmer's Reference, Scrollable Cursor Types (static, dynamic,
  keyset, mixed):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrollable-cursor-types?view=sql-server-ver17
- ODBC Programmer's Reference, Number of Rows Fetched and Status (row status
  and rows-fetched buffers):
  https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/number-of-rows-fetched-and-status?view=sql-server-ver17

## Implementation status

- **Design accepted (this ADR).**
- **Landed:**
  - `9-scroll-fetch-spec` froze `docs/test-specs/phase-9/sql-fetch-scroll.md`
    and `docs/test-specs/phase-9/sql-extended-fetch.md` with verbatim Reference
    digests, the orientation matrix, rowset/status semantics, and SQLSTATEs.
  - `9-scroll-cursor-wire` added the proto fields, the Rust codec, the host
    cursor state, the mock, and all three samples, including capability
    negotiation and conformance coverage for `start_row`/`row_count`. The
    static snapshot applies to query and catalog result sets; forward-only
    results keep the sequential page model. `SQLFetch` on a static cursor
    requests the next absolute page.
- **Landed, in order:**
  - `9-sql-fetch-scroll` exports `SQLFetchScroll`, wires the cursor
    attributes and `SQLGetInfo` values, updates the export table and
    `docs/odbc-support.md`, and adds ABI/conformance tests.
  - `9-sql-extended-fetch` exports `SQLExtendedFetch` with the 2.x output
    buffers and error quirks, updates the export table, and adds tests.
- **Bookmarks (decision 12), task `9-cursor-bookmarks`:** landed the bookmark
  hello capability, `Row.bookmark`, `FetchRequest.bookmark`/
  `bookmark_offset`, host-owned `SQL_ATTR_USE_BOOKMARKS`/
  `SQL_ATTR_FETCH_BOOKMARK_PTR`, `SQLBindCol(0)`/`SQLGetData(0)`,
  `SQL_FETCH_BOOKMARK` in both fetch entrypoints, the `SQLGetInfo` bookmark
  bits, and the mock/sample support. A host-local catalog result set
  (`SQLGetTypeInfo`) carries its 1-based row positions as bookmarks and
  resolves a bookmark fetch from its buffered page without a request. The
  fixed-bookmark and 2.x success paths that SQLSRV32 cannot capture are
  covered host-only in `test-harness/tests/statement_bookmarks.rs`.
- **Bookmark descriptor record (decision 14), task
  `9-bookmark-descriptor-record`:** column 0 in the IRD and record 0 in an
  implicit or explicitly allocated application descriptor are implemented
  host-locally for `SQLDescribeCol`, `SQLColAttribute`,
  `SQLGetDescField`/`SQLGetDescRec`, and `SQLSetDescField`/`SQLSetDescRec`;
  no wire change. The frozen shape and the host-only coverage are in
  `docs/test-specs/phase-9/sql-fetch-scroll.md`.
- **Later fix (supersedes the deferred note in decisions 4 and 5):**
  `2-sql-fetch-executed-no-result` resolves the `SQLFetch` `HY010`/`24000`
  conflation. `SQLFetch` now reports `SQL_ERROR`/`24000` for an executed
  statement with no result set and keeps `HY010` for a never-executed or
  prepared-not-executed statement, matching the reference's rows.
- **Deferred:** see decision 10 and `docs/deferred.md`.
