# 0041 — Scrollable cursor concurrency: keyset-driven, dynamic, and mixed cursors, row identity/version, and updatable-cursor simulation

- **Status:** Proposed
- **Implementation:** not implemented — keyset-driven, dynamic, and mixed cursors are not implemented; design only
- **Date:** 2026-12-23
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Grill:** required — [notes](grill-notes/0041-scrollable-cursor-concurrency-grill-notes.md)
- **Related:** ADR 0001 (one sidecar per environment), ADR 0002
  (per-environment serialization, deadlines, cancel), ADR 0003 (host code
  placement by object), ADR 0007 (gRPC transport, additive evolution), ADR 0010
  (scrollable cursors; decisions 1, 2, 3, 5, 8, 10, 13 are amended here), ADR
  0012 (statement-attribute pass-through; `SQL_ATTR_SIMULATE_CURSOR` becomes
  host-owned), ADR 0015 (sample implementations and conformance tiers), ADR
  0040 (bulk operations and multirow `SQLSetPos`, in flight, PR #931;
  `RowChange::ADDED` and own inserts meet it), `docs/deferred/open.md`
  `DEF-2026-12-07-keyset-driven-dynamic-and-mixed-cursors` and
  `DEF-2026-12-07-sensitive-updatable-cursors-and-sql-attr`,
  `docs/test-specs/phase-9/sql-fetch-scroll.md`,
  `docs/test-specs/phase-9/sqlsetpos.md`, `proto/driver.proto`,
  `proto/statement.proto`, `proto/row.proto`, `proto/page.proto`,
  `crates/flex-odbc-proto/build.rs`, `crates/flex-odbc-proto/src/lib.rs`,
  `crates/flex-odbc-server/src/capability.rs`,
  `crates/flex-odbc-server/src/router.rs`,
  `crates/flex-odbc-server/src/authorization.rs`, `sdk/src/sidecar.rs`,
  `sdk/src/ipc/grpc.rs`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/handles/statement.rs`,
  `sdk/src/odbc/ffi/statement/attributes.rs`,
  `sdk/src/odbc/ffi/statement/fetch.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/odbc/mod.rs`, `test-harness/src/bin/mock_sidecar/`,
  `test-harness/tests/statement_set_pos.rs`,
  `test-harness/tests/statement_static_cursor.rs`, and the three samples
  (`samples/rust-sample/`, `samples/csharp-sample/`, `samples/java-sample/`);
  Microsoft ODBC 3.5 Programmer's Reference:
  [Scrollable Cursor Types](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrollable-cursor-types?view=sql-server-ver17),
  [Keyset-Driven Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/keyset-driven-cursors?view=sql-server-ver17),
  [ODBC Dynamic Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-dynamic-cursors?view=sql-server-ver17),
  [Mixed Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/mixed-cursors?view=sql-server-ver17),
  [Cursor Characteristics and Cursor Type](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/cursor-characteristics-and-cursor-type?view=sql-server-ver17),
  [SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17),
  [SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17),
  [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17),
  [SQLFetch](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetch-function?view=sql-server-ver17),
  [Simulating Positioned Update and Delete Statements](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/simulating-positioned-update-and-delete-statements?view=sql-server-ver17),
  [SQLGetInfo](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlgetinfo-function?view=sql-server-ver17)
- **Amends:** ADR 0010 decisions 1 (supported cursor types), 2 (attribute
  consistency and substitution), 3 (wire model), 5 (row status), 8
  (`SQLGetInfo` values), 10 (deferred list), and 13 (positioned
  update/delete/refresh). Corrections carried here: (a) an updatable static
  cursor reads back `SQL_SENSITIVITY_UNSPECIFIED`, never `INSENSITIVE` (the
  reference forbids an insensitive cursor from being updatable; ADR 0010
  decision 13 said the LOCK static cursor "remains insensitive"); (b)
  `SQL_SENSITIVITY_INSENSITIVE` implies `SQL_CONCUR_READ_ONLY` (today's host
  leaves a prior LOCK in place, an invalid pair); (c) `SQL_CA1_POS_POSITION`
  is advertised for static whenever static is supported (the host-local
  `SQL_POSITION` works without `supports_set_pos`). ADR 0012's pass-through
  list loses `SQL_ATTR_SIMULATE_CURSOR` (it becomes host-owned, section 6). ADR
  0010 decisions 4 (orientation resolution in the host), 6-7
  (`SQLFetchScroll`/`SQLExtendedFetch`), 9 (memory bounds), 11 (roadmap
  amendment), 12 (bookmarks), 14 (bookmark descriptor), and 15 (block
  `SQLGetData`) are unchanged; bookmarks stay static-only.
- **Wire impact:** additive. `HelloRequest.supports_live_cursors = 20` and
  `HelloResponse.supports_live_cursors = 27` (next free after ADR 0040's
  in-flight 18 and 25 and the implemented `supports_browse_connect = 19/26`).
  No new `Request`/`Response` envelope entry: the
  existing `execute = 19`, `exec_direct = 20`, `fetch = 21`, and `set_pos = 42`
  messages gain optional fields (section 3). `Row` gains `key = 3`,
  `version = 4`, and `change = 5`; `ExecuteRequest` gains `cursor = 8` and
  `keyset_size = 9`; `ExecDirectRequest` gains `cursor = 9` and
  `keyset_size = 10`; `FetchRequest` gains `anchor_key = 8`, `anchor = 9`, and
  `offset = 10`; `SetPosRequest` gains `row_key = 7`, `concurrency = 8`,
  `expected_version = 9`, and `expected_values = 10`. The reply reuses
  `OperationResponse` and its `page`/`affected_rows`/`status`/`sql_state`
  fields. No new `OperationResponse` field, so ADR 0040's `bulk_rows = 14`
  is untouched. Verified against PR #931 (`refs/pull/931/head`): it adds
  `Request.bulk = 46`, `HelloRequest` 18, `HelloResponse` 25,
  `OperationResponse` 14, and `BulkRequest`/`BulkRow`/`BulkRowResult`, and adds
  no fields to `SetPosRequest` or `Row`; `BulkRowResult.row = 5` reuses `Row`.
  If ADR 0040 later adds `SetPosRequest` or `Row` fields, 0041's fields shift
  to the next free numbers when implementation lands. No governed-request count
  change (no new request body), no `PROTOCOL_VERSION` bump, no new
  `ServerConfig` flag, no new attribute id. The host sends every new field only
  to a sidecar that advertised `supports_live_cursors = 27` (and
  `supports_set_pos = 11` where the field is conditional); a sidecar without 27
  never receives one and keeps today's behavior except the corrections listed
  in section 11.

## Context

### Shipped state

ADR 0010 decisions 1-15 are implemented for forward-only and static cursors:

- `CursorType` has two values, `ForwardOnly` and `Static`
  (`sdk/src/odbc/result_set.rs`). `SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_KEYSET_DRIVEN`
  or `SQL_CURSOR_DYNAMIC` substitutes `SQL_CURSOR_STATIC` when the sidecar
  advertises `supports_static_cursor` and `SQL_CURSOR_FORWARD_ONLY` otherwise,
  with `SQL_SUCCESS_WITH_INFO`/`01S02` (`sdk/src/odbc/attributes.rs`,
  `apply_cursor_type`).
- `SQL_ATTR_CURSOR_SENSITIVITY = SQL_SENSITIVITY_SENSITIVE` is `HYC00`;
  `SQL_SENSITIVITY_INSENSITIVE` implies static but does not set
  `SQL_CONCUR_READ_ONLY` (a current defect corrected in section 2).
- `SQL_ATTR_KEYSET_SIZE` accepts 0 and substitutes any positive value with 0
  and `01S02`.
- `SQL_CONCUR_READ_ONLY` is the only effective concurrency without
  `supports_static_cursor && supports_set_pos`; with both, `SQL_CONCUR_LOCK` is
  accepted and `VALUES`/`ROWVER` substitute `LOCK` with `01S02` (ADR 0010
  decision 13). The LOCK path stores `SQL_SENSITIVITY_INSENSITIVE`, which
  contradicts the reference rule that insensitive cursors are never updatable.
- `SQL_ATTR_SIMULATE_CURSOR` is forwarded to the sidecar after the
  open-cursor/prepared gates; the mock and samples reject it with `HYC00`.
- `SQLGetInfo` reports `SQL_SCROLL_OPTIONS` `0x11` with static, keyset/dynamic
  attribute masks `0`, `SQL_STATIC_SENSITIVITY` 0, and `SQL_ROW_UPDATES` `"N"`
  (`sdk/src/odbc/info.rs`).
- `SQLSetPos` implements single-row `SQL_POSITION`, `SQL_REFRESH`,
  `SQL_UPDATE`, and `SQL_DELETE` over a static snapshot, addressed by 1-based
  absolute row (`SetPosRequest.row_number`), capability-gated by
  `supports_set_pos` (`sdk/src/odbc/ffi/statement/fetch.rs`). `SQL_POSITION`
  is host-local and works without `supports_set_pos`; the host keeps one
  buffered `Page` and splices a mutated row into it with `replace_rowset_row`.
- `Row` carries `cells` and `bookmark`; `Page` carries `first_row` and
  `row_count`; `FetchRequest` carries `start_row`, `bookmark`,
  `bookmark_offset`, `max_rows`, and `max_bytes`.

Two deferred items record the gap:

- `DEF-2026-12-07-keyset-driven-dynamic-and-mixed-cursors`: the ADR supports
  forward-only and static only; keyset, dynamic, and mixed cursors need row
  identity or row versions, delete/update detection, and a live re-fetch
  contract that neither the wire nor the samples have.
- `DEF-2026-12-07-sensitive-updatable-cursors-and-sql-attr`: the driver
  supports only read-only, insensitive cursors; `SQL_SENSITIVITY_SENSITIVE`,
  the updatable concurrencies, and `SQL_ATTR_SIMULATE_CURSOR` are substituted
  or rejected; there is no positioned update/delete to simulate.

### What the reference requires

- **Cursor types** ([Scrollable Cursor Types](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/scrollable-cursor-types?view=sql-server-ver17),
  [Keyset-Driven Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/keyset-driven-cursors?view=sql-server-ver17),
  [ODBC Dynamic Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/odbc-dynamic-cursors?view=sql-server-ver17),
  [Mixed Cursors](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/mixed-cursors?view=sql-server-ver17)):
  - Keyset-driven saves the keys for the result set at open, fixing apparent
    membership and order; values are re-read live by key. Deleted rows and
    rows whose key values changed appear as holes. Rows inserted by others are
    never visible. It always detects changes made by itself and others; it can
    optionally remove the keys for rows it deletes itself and then cannot
    detect its own deletes; whether it detects its own deletes (and own
    inserts) is reported through `SQL_STATIC_SENSITIVITY`. The status array
    may contain `SQL_ROW_UPDATED`, `SQL_ROW_DELETED`, or `SQL_ROW_ADDED` for
    rows it detects as updated, deleted, or inserted; the common
    implementation stores keys and row-version information in a temporary
    table.
  - Dynamic re-evaluates membership, order, and values on every fetch; it
    cannot return `SQL_ROW_DELETED` (deleted rows are absent);
    `SQL_ROW_ADDED` is returned only for a row inserted through `SQLSetPos`,
    not for another cursor's insert; it is commonly simulated by re-executing
    an ordered `SELECT` with predicates on the last row's unique key.
  - Mixed is keyset-driven inside a keyset of `SQL_ATTR_KEYSET_SIZE` rows and
    dynamic outside it: scrolling outside the keyset fetches the requested
    rows dynamically and builds a new keyset. A keyset size equal to the result
    set is keyset-driven; a keyset size of 1 is dynamic-equivalent.
- **Attributes** ([SQLSetStmtAttr](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetstmtattr-function?view=sql-server-ver17),
  [Cursor Characteristics and Cursor Type](https://learn.microsoft.com/en-us/sql/odbc/reference/develop-app/cursor-characteristics-and-cursor-type?view=sql-server-ver17)):
  - Whenever the application sets any of `SQL_ATTR_CONCURRENCY`,
    `SQL_ATTR_CURSOR_SCROLLABLE`, `SQL_ATTR_CURSOR_SENSITIVITY`, or
    `SQL_ATTR_CURSOR_TYPE`, the driver makes any required change to the other
    attributes so they remain consistent. The implicit setting is
    driver-defined except two mandatory rules: forward-only cursors are never
    scrollable; insensitive cursors are never updatable (concurrency
    read-only). The reference then tabulates the consequences:
    - `READ_ONLY` ⇒ sensitivity `INSENSITIVE`;
    - `LOCK`/`ROWVER`/`VALUES` ⇒ sensitivity `UNSPECIFIED` or `SENSITIVE` as
      the driver defines (never `INSENSITIVE`);
    - `NONSCROLLABLE` ⇒ type `FORWARD_ONLY`; `SCROLLABLE` ⇒ type `STATIC`,
      `KEYSET_DRIVEN`, or `DYNAMIC` (never `FORWARD_ONLY`);
    - `INSENSITIVE` ⇒ concurrency `READ_ONLY` + type `STATIC`;
    - `SENSITIVE` ⇒ concurrency `LOCK`/`ROWVER`/`VALUES` (never `READ_ONLY`) +
      type `FORWARD_ONLY`/`STATIC`/`KEYSET_DRIVEN`/`DYNAMIC` as the driver
      defines;
    - `UNSPECIFIED` ⇒ any concurrency and type as the driver defines;
    - type `DYNAMIC` ⇒ scrollable + sensitivity `SENSITIVE` only if
      concurrency is not `READ_ONLY`;
    - type `KEYSET_DRIVEN` ⇒ scrollable + sensitivity `UNSPECIFIED` or
      `SENSITIVE` if concurrency is not `READ_ONLY`;
    - type `STATIC` ⇒ scrollable + sensitivity `INSENSITIVE` if concurrency
      is `READ_ONLY`, else `UNSPECIFIED` or `SENSITIVE`;
    - type `FORWARD_ONLY` ⇒ non-scrollable.
  - `SQL_ATTR_CURSOR_TYPE`: mixed and dynamic substitute, in order, a
    keyset-driven or static cursor; keyset-driven substitutes static; `01S02`.
  - `SQL_ATTR_KEYSET_SIZE`: 0 is a fully keyset-driven cursor; a positive
    value selects a mixed cursor; a value above the maximum substitutes that
    maximum with `01S02`; `SQLFetch`/`SQLFetchScroll` returns an error
    (`HY107`) when the keyset size is greater than 0 and less than the rowset
    size.
  - `SQL_ATTR_CURSOR_SENSITIVITY`: `SQL_SENSITIVE` makes all changes by
    another cursor visible; `SQL_INSENSITIVE` shows the result set "without
    reflecting any changes made to it by any other cursor" and is read-only +
    static; `SQL_UNSPECIFIED` is the default.
  - `SQL_ATTR_CONCURRENCY`: when the requested concurrency is unsupported for
    the current cursor type, the driver changes the cursor type at execution
    time and issues `01S02` from `SQLExecDirect` or `SQLPrepare`; when the
    specified concurrency is not supported by the data source, the driver
    substitutes a different concurrency with `01S02` — `VALUES` ↔ `ROWVER`,
    and `LOCK` → `ROWVER` or `VALUES` in order. Open cursor `24000`, prepared
    `HY011`.
  - `SQL_ATTR_SIMULATE_CURSOR`: `SQL_SC_NON_UNIQUE` (0), `SQL_SC_TRY_UNIQUE`
    (1), `SQL_SC_UNIQUE` (2, default). If the data source provides native SQL
    support for positioned update and delete statements and the driver does
    not simulate cursors, `SQL_SC_UNIQUE` returns `SQL_SUCCESS` and
    `SQL_SC_TRY_UNIQUE`/`SQL_SC_NON_UNIQUE` return `SQL_SUCCESS_WITH_INFO`
    (no substitute value or SQLSTATE is named for that branch). Unsupported
    simulation levels substitute (`UNIQUE` → `TRY_UNIQUE`/`NON_UNIQUE`;
    `TRY_UNIQUE` → `NON_UNIQUE`) with `01S02`, and `01S02`'s list of
    substitutable attributes includes `SQL_ATTR_SIMULATE_CURSOR`. Open cursor
    `24000`, prepared `HY011`.
- **Positioned operations and optimistic concurrency**
  ([SQLSetPos](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlsetpos-function?view=sql-server-ver17),
  [SQLFetchScroll](https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlfetchscroll-function?view=sql-server-ver17)):
  - `SQL_CONCUR_LOCK` updates/deletes only if the row is still lockable;
    `SQL_CONCUR_ROWVER` compares row versions; `SQL_CONCUR_VALUES` compares
    column values; a row that changed since it was fetched is rejected with
    `SQL_SUCCESS_WITH_INFO`/`01001` (cursor operation conflict), and the row
    status element becomes `SQL_ROW_ERROR`. `SQLFetchScroll` updates the
    optimistic-concurrency values whenever it fetches a new rowset, including
    a refetch (`SQL_FETCH_RELATIVE` 0); `SQL_REFRESH` "might update" them.
  - `SQLSetPos` SQLSTATEs: `01001`, `21S02`, `24000`, `42000` (lock failure),
    `HY092` (`UPDATE`/`DELETE` at read-only concurrency), `HY107` (row out of
    range), `HY109` (forward-only, deleted/unfetched row), `HYC00` (operation
    or lock unsupported), `HYT00`/`HYT01`.
  - `SQL_REFRESH` does not change a `SQL_ROW_DELETED` status; a successful
    refresh changes `SQL_ROW_ADDED` to `SQL_ROW_SUCCESS` and `SQL_ROW_UPDATED`
    to the row's new status.
  - Deleted rows are visible to static and keyset-driven cursors (holes) and
    invisible to dynamic cursors.
  - `SQLFetchScroll` returns `01S06` when a prior/relative-negative/absolute-
    negative fetch overlaps the start of the result set; the rules use the
    current rowset start and the last result row. `HY107` is the keyset-size
    row above. An absolute fetch on a dynamic cursor is not atomic (fetch
    first, then relative); row positions in a dynamic cursor are undetermined.
  - `SQL_ATTR_SIMULATE_CURSOR` describes simulating positioned SQL statements
    (`WHERE CURRENT OF`) with searched `UPDATE`/`DELETE`; this driver executes
    no positioned SQL statements (section 6).

### Constraints

- The host owns ODBC semantics; the sidecar owns data and cursor state
  (`CLAUDE.md`). The host retains one page (`ADR 0010` decision 9), not a row
  map.
- Every wire change is additive and capability-gated with no
  `PROTOCOL_VERSION` bump (`.claude/rules/wire-protocol.md`).
- ADR 0040 (bulk operations) is in flight and claims ADR number 0040 and
  `Request.bulk = 46`, `HelloRequest.supports_bulk_operations = 18`,
  `HelloResponse.supports_bulk_operations = 25`, and
  `OperationResponse.bulk_rows = 14`. `HelloRequest.supports_browse_connect = 19`
  and `HelloResponse.supports_browse_connect = 26` are implemented (Phase 6),
  so this ADR takes 0041 and the next free capability numbers 20/27; it does
  not reuse those numbers.
- This is a docs-only task: the decisions, the phase-9 spec update, and the
  DEF resolution land here; implementation is a follow-up.

## Decisions

### 1. Scope and capability negotiation

Add keyset-driven, dynamic, and mixed cursors; `SQL_SENSITIVITY_SENSITIVE`;
updatable `SQL_CONCUR_LOCK`, `SQL_CONCUR_ROWVER`, and `SQL_CONCUR_VALUES`; and
host-owned `SQL_ATTR_SIMULATE_CURSOR`. One new hello capability pair gates the
whole live-cursor surface:

- `HelloRequest.supports_live_cursors = 20` (host can send the new execute,
  fetch, and set-pos fields) and
- `HelloResponse.supports_live_cursors = 27` (sidecar serves them).

Define `positioned_operations = supports_static_cursor && supports_set_pos`
(bits 6 and 11), the existing LOCK gate. A sidecar advertising
`supports_set_pos` without `supports_static_cursor` has no positioned
operations (SQLSetPos on a forward-only cursor is `HY109`) and stays read-only,
unchanged.

**Sidecar contract when 27 is set.** The sidecar:

1. advertises `supports_static_cursor = 6` (a sidecar that sets 27 without 6 is
   treated as not live-capable);
2. serves keyset-driven (including mixed via `keyset_size > 0`) and dynamic
   cursors for **every** result set it materializes, honoring the `cursor` and
   `keyset_size` execute fields and the `FetchRequest` anchor fields — there is
   no per-result-set cursor-type substitution; a resource failure is `HY001`
   (section 9);
3. assigns every row of every scrollable cursor (static included) an opaque,
   non-empty `Row.key` and `Row.version`, and reports `Row.change` on every
   row it returns from a live cursor;
4. honors the conditional `SetPosRequest` fields (`row_key`, `row_number`
   fallback, `concurrency`, `expected_version`, `expected_values`) on every
   cursor type when `positioned_operations` holds, returns the updated row as
   a one-row `Page` on `SQL_UPDATE`, and reports an optimistic conflict as
   `OperationStatus::SUCCESS_WITH_INFO`, `success = true`,
   `sql_state = "01001"`, and `affected_rows = 0`;
5. when it advertises 27 without `positioned_operations`, serves live cursors
   read-only: `SQLSetPos` `REFRESH`/`UPDATE`/`DELETE` stays `HYC00` and the
   host substitutes updatable concurrencies with `SQL_CONCUR_READ_ONLY`
   (`01S02`).

**Without 27.** Keyset/dynamic substitute static or forward-only with `01S02`;
`SQL_SENSITIVITY_SENSITIVE` is `HYC00`; positive keyset sizes substitute 0 with
`01S02`; concurrency substitution follows ADR 0010 decision 13; the host never
sends a new field. The behavior corrections of section 11 apply to no-live
sidecars too.

One bit, not separate keyset/dynamic/version bits: all three cursor types
share the same row-identity, version, and change-detection machinery, and
optimistic concurrency reuses `supports_set_pos` plus the contract above.

### 2. Cursor types and attribute consistency

The host's effective cursor model gains `KeysetDriven` and `Dynamic` (mixed is
`KeysetDriven` with an effective keyset size greater than 0). The reference
has no `SQL_CURSOR_MIXED` value; mixed is requested as
`SQL_ATTR_CURSOR_TYPE = SQL_CURSOR_KEYSET_DRIVEN` with
`SQL_ATTR_KEYSET_SIZE > 0`.

**`SQL_ATTR_CURSOR_TYPE`:**

| Requested | Live-capable sidecar (27) | No live capability |
|---|---|---|
| `SQL_CURSOR_FORWARD_ONLY` | forward-only, non-scrollable; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` | same |
| `SQL_CURSOR_STATIC` | static (requires 6), scrollable; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` | same (requires 6) |
| `SQL_CURSOR_KEYSET_DRIVEN` | keyset-driven (mixed if keyset size > 0), scrollable; sensitivity `UNSPECIFIED` | static if 6 else forward-only, `01S02` |
| `SQL_CURSOR_DYNAMIC` | dynamic, scrollable; sensitivity `SENSITIVE` if concurrency is not read-only else `UNSPECIFIED` | static if 6 else forward-only, `01S02` |

The no-live row follows the reference's substitution order (dynamic/mixed ->
keyset or static; keyset -> static) with keyset unavailable, so static is the
only scrollable substitute. The substitute is valid until the cursor closes and
is restored on close (ADR 0010 decision 2).

**Implied changes and substitutions.** Two distinct mechanisms:

- An **implied change** is the reference consistency table's required change to
  the other attributes when one is set. It updates the stored (requested)
  attribute state, reads back immediately, and **persists across cursor close**
  (it is the application's attribute state, not a substitute).
- A **substitution** is an unsupported value replaced by a supported one with
  `SQL_SUCCESS_WITH_INFO`/`01S02`; the substitute is valid until the cursor
  closes and the previous requested value is restored then.

Implied-change rules (last set wins; no warning):

| Set | Implied changes |
|---|---|
| `CURSOR_SENSITIVITY = INSENSITIVE` (requires 6; else `HYC00`) | type `STATIC`; concurrency `READ_ONLY`; sensitivity `INSENSITIVE` |
| `CURSOR_SENSITIVITY = SENSITIVE` (requires 27 + 6 + 11; else `HYC00`) | type `DYNAMIC`; concurrency `LOCK` if it was `READ_ONLY`; sensitivity `SENSITIVE` |
| `CURSOR_SENSITIVITY = UNSPECIFIED` | sensitivity `UNSPECIFIED` only |
| `CURSOR_TYPE = FORWARD_ONLY` | scrollable `NONSCROLLABLE`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_TYPE = STATIC` | scrollable `SCROLLABLE`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_TYPE = KEYSET_DRIVEN` | scrollable `SCROLLABLE`; sensitivity `UNSPECIFIED` |
| `CURSOR_TYPE = DYNAMIC` | scrollable `SCROLLABLE`; sensitivity `SENSITIVE` if updatable else `UNSPECIFIED` |
| `CURSOR_SCROLLABLE = NONSCROLLABLE` | type `FORWARD_ONLY`; sensitivity `INSENSITIVE` if read-only else `UNSPECIFIED` |
| `CURSOR_SCROLLABLE = SCROLLABLE` (requires 6; else `HYC00`) | from forward-only: type `DYNAMIC` if sensitivity is `SENSITIVE` else `STATIC`; already scrollable: unchanged |
| `CONCURRENCY = READ_ONLY` | sensitivity `INSENSITIVE` for forward-only/static; `UNSPECIFIED` for keyset/dynamic |
| effective concurrency `LOCK`/`ROWVER`/`VALUES` | sensitivity `SENSITIVE` for dynamic; `UNSPECIFIED` for forward-only/static/keyset |

No set sequence can leave an insensitive cursor updatable or a sensitive
cursor read-only: `SENSITIVE` implies an updatable concurrency and `DYNAMIC`;
setting `STATIC`/`FORWARD_ONLY` afterwards moves sensitivity to
`UNSPECIFIED`; setting `READ_ONLY` moves a dynamic cursor to `UNSPECIFIED`.

**`SQL_ATTR_CONCURRENCY`:**

- `SQL_CONCUR_READ_ONLY`: stored; implied sensitivity as above.
- `SQL_CONCUR_LOCK`: accepted when `positioned_operations` (6 + 11) on any
  cursor type (static, keyset, dynamic); otherwise substitutes read-only with
  `01S02` (restored on close). Sensitivity `SENSITIVE` for dynamic, else
  `UNSPECIFIED`; never `INSENSITIVE` (corrects ADR 0010 decision 13).
- `SQL_CONCUR_ROWVER` / `SQL_CONCUR_VALUES`: accepted natively when
  27 + `positioned_operations`; otherwise the driver-defined fallback chain of
  ADR 0010 decision 13 applies (the reference's own order is partner-first
  `VALUES` ↔ `ROWVER`, then `LOCK` → `ROWVER`/`VALUES`; this driver has no
  versions without 27): without 27, substitute `LOCK` with `01S02` when
  `positioned_operations`, else substitute `READ_ONLY` with `01S02`; with 27
  but without `positioned_operations`, substitute `READ_ONLY` with `01S02`.
  The requested value is restored on close. Sensitivity `SENSITIVE` for
  dynamic, else `UNSPECIFIED`.
- Setting an updatable concurrency while the effective type is forward-only
  leaves the type forward-only at set time; at `SQLPrepare` or `SQLExecDirect`
  the driver changes the effective type to static (requires 6) and warns
  `01S02` from that call (a substitution, restored on close), per the
  reference's execution-time rule. Without 6 it substitutes the concurrency to
  `READ_ONLY` and sensitivity to `INSENSITIVE` with `01S02` from the same call.
  The host resolves the effective type at prepare and execute.
- Unknown value `HY024`; open cursor `24000`; prepared `HY011` (unchanged).

**`SQL_ATTR_CURSOR_SCROLLABLE`:** `NONSCROLLABLE` and `SCROLLABLE` as in the
implied-change table; `SCROLLABLE` without 6 is `HYC00` (unchanged); other
values `HY024`.

**`SQL_ATTR_CURSOR_SENSITIVITY`:** `UNSPECIFIED`, `INSENSITIVE`, `SENSITIVE`
as in the implied-change table; `INSENSITIVE` without 6 and `SENSITIVE`
without 27 + 6 + 11 are `HYC00`; invalid values `HY024`.

**`SQL_ATTR_KEYSET_SIZE`:**

- Without 27: unchanged (0 accepted; a positive value stores the request,
  substitutes the effective 0 with `01S02`; a negative value is `HY024`).
- With 27: 0 is accepted (fully keyset-driven); a value in
  `1..=MAX_KEYSET_SIZE` is accepted and read back; any value above
  `MAX_KEYSET_SIZE`, including the all-ones `SQLULEN` bit pattern, substitutes
  `MAX_KEYSET_SIZE` with `01S02` (restored on close). Under 27 the host reads
  the `SQLULEN` value unsigned, so the all-ones pattern is above the maximum
  (a substitution, not a negative `HY024`); the existing signed negative check
  stays for sidecars without 27.
  `MAX_KEYSET_SIZE = 65_535`, the maximum `SQL_ATTR_ROW_ARRAY_SIZE`, so any
  legal rowset can be paired with a keyset size at least as large; the
  sidecar's own cap still bounds memory (`HY001`).
- An open cursor keeps the keyset size it was installed with: both the 0 and
  the positive branch guard on the open cursor (today's 0 branch stores the
  effective 0 while a cursor is open — corrected in Slice 1); the request
  applies to the next cursor and is restored on close.
- `SQLFetch`, `SQLFetchScroll`, and `SQLExtendedFetch` return
  `SQL_ERROR`/`HY107` when the effective cursor type is keyset-driven, the
  effective keyset size is greater than 0, and it is less than the rowset
  size.
- The attribute is stored and read back for static/dynamic cursors and has no
  wire effect there.

**State gates** are unchanged: setting `SQL_ATTR_CURSOR_TYPE`,
`SQL_ATTR_CONCURRENCY`, `SQL_ATTR_SIMULATE_CURSOR`, or `SQL_ATTR_USE_BOOKMARKS`
on an open cursor is `24000`, on a prepared statement `HY011`, both before the
value check. `SQL_ATTR_SIMULATE_CURSOR` is host-owned (section 6).

**Sensitivity matrix (effective read-back).**

| Cursor type | `READ_ONLY` | `LOCK` | `ROWVER` | `VALUES` |
|---|---|---|---|---|
| forward-only | `INSENSITIVE` | not kept: at prepare/execute type becomes static (`01S02`) or concurrency becomes read-only | same | same |
| static | `INSENSITIVE` | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` |
| keyset-driven / mixed | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` | `UNSPECIFIED` |
| dynamic | `UNSPECIFIED` | `SENSITIVE` | `SENSITIVE` | `SENSITIVE` |

Never `INSENSITIVE` with an updatable concurrency. The reference's
`READ_ONLY` ⇒ `INSENSITIVE` row conflicts with its own `SQL_INSENSITIVE`
definition ("without reflecting any changes made to it by any other cursor")
for keyset-driven and dynamic cursors, which observe live changes; the driver
reads back `UNSPECIFIED` for those two types and records this as a documented
reference conflict (section 11). The `SENSITIVE`/`UNSPECIFIED` choices for
static and keyset-driven are the driver-defined choices the table allows:
`UNSPECIFIED` for an updatable static or keyset cursor, `SENSITIVE` for an
updatable dynamic cursor.

### 3. Wire model: row identity, version, change flags, and live fetches

Additive protocol v1 changes (field numbers are the next free on the current
`main` and after ADR 0040's in-flight fields, verified against
`refs/pull/931/head`):

```proto
// proto/row.proto
enum RowChange {
    ROW_CHANGE_UNSPECIFIED = 0; // unchanged, or no change detection
    ROW_CHANGE_UPDATED = 1;     // values changed since the row was last delivered
    ROW_CHANGE_DELETED = 2;     // keyset/mixed hole: key exists, row is gone
    ROW_CHANGE_ADDED = 3;       // own insert only (SQLSetPos SQL_ADD / SQLBulkOperations)
}

message Row {
    repeated Cell cells = 1;
    uint64 bookmark = 2;
    bytes key = 3;              // opaque row identity within the open cursor
    bytes version = 4;          // opaque row version for SQL_CONCUR_ROWVER
    RowChange change = 5;       // change observed since the row was last delivered
}

// proto/statement.proto
enum CursorMode {
    CURSOR_MODE_UNSPECIFIED = 0; // forward-only unless legacy static_cursor = true
    CURSOR_MODE_STATIC = 1;
    CURSOR_MODE_KEYSET = 2;      // keyset-driven; keyset_size > 0 selects mixed
    CURSOR_MODE_DYNAMIC = 3;
}

message ExecuteRequest {
    // fields 1-7 unchanged ...
    CursorMode cursor = 8;
    uint64 keyset_size = 9;      // SQL_ATTR_KEYSET_SIZE for KEYSET; 0 = full keyset
}

message ExecDirectRequest {
    // fields 1-8 unchanged ...
    CursorMode cursor = 9;
    uint64 keyset_size = 10;
}

enum FetchAnchor {
    FETCH_ANCHOR_UNSPECIFIED = 0; // existing start_row/bookmark semantics (static)
    FETCH_ANCHOR_AFTER = 1;       // rows after anchor_key; empty = first page
    FETCH_ANCHOR_BEFORE = 2;      // rows before anchor_key, in result order; empty = last page
    FETCH_ANCHOR_FIRST = 3;
    FETCH_ANCHOR_LAST = 4;        // last complete rowset (LastResultRow - RowsetSize + 1)
    FETCH_ANCHOR_ABSOLUTE = 5;    // start_row (1-based) or offset < 0 from the end
    FETCH_ANCHOR_RELATIVE = 6;    // offset rows from anchor_key (0 = refetch the rowset)
}

message FetchRequest {
    // fields 1-7 unchanged ...
    bytes anchor_key = 8;         // live cursor: opaque Row.key the page is relative to
    FetchAnchor anchor = 9;       // UNSPECIFIED = existing static semantics
    sint64 offset = 10;           // RELATIVE offset, or negative ABSOLUTE from the end
}

enum SetPosConcurrency {
    SET_POS_CONCURRENCY_UNSPECIFIED = 0; // unconditional positioned operation (LOCK)
    SET_POS_CONCURRENCY_ROWVER = 1;
    SET_POS_CONCURRENCY_VALUES = 2;
}

message SetPosRequest {
    // fields 1-6 unchanged ...
    bytes row_key = 7;            // live cursor: target Row.key when in the buffered page
    SetPosConcurrency concurrency = 8;
    bytes expected_version = 9;   // ROWVER: the Row.version last delivered
    repeated SetPosValue expected_values = 10; // VALUES: cells last delivered
}
```

**Execute fields.** `static_cursor` stays and keeps its meaning for a sidecar
without 27. With 27, the host sets `cursor` to the effective type and
`static_cursor = true` for `STATIC` and `KEYSET` and `false` for `DYNAMIC`;
`keyset_size` is the effective `SQL_ATTR_KEYSET_SIZE` for `KEYSET` and 0
otherwise. `cursor` and `keyset_size` are never sent to a sidecar without 27.

**Row identity and version.**

- `Row.key` is an opaque byte string, unique among the rows of one open cursor
  and stable for the cursor's lifetime. The sidecar chooses it (for example a
  unique key's encoded values, a rowid, or an internal row identity). The host
  never interprets it; it echoes it in `FetchRequest.anchor_key` and
  `SetPosRequest.row_key` and keeps it with the buffered page row. For dynamic
  and mixed cursors the sidecar must be able to locate a row's order position
  from the key or from its retained ordered keys (below).
- `Row.version` is an opaque byte string that changes on every update to the
  row and is non-empty for every row of a live-capable sidecar's scrollable
  cursor (static included), so `SQL_CONCUR_ROWVER` has a token to send. The
  host never compares versions; the sidecar does, atomically, inside
  `SetPosRequest`.
- A keyset cursor captures its keyset at execute: the first `keyset_size` rows
  in result order for mixed, or every row for a full keyset (`keyset_size = 0`),
  bounded by `row_limit` and the sidecar's cap. The keyset stores each key and
  the row version at keyset creation (the reference's key + row-version table).
- A dynamic cursor reports a key per delivered row; the sidecar retains the
  ordered keys of the current/last-delivered rowset (bounded by rowset size)
  for anchor and position resolution. A mixed cursor keeps a contiguous window
  of `keyset_size` rows anchored at the current window start.
- `Row.bookmark` is 0 for live cursors (bookmarks stay static-only).

**Fetch semantics for live cursors.** Static cursors keep the existing
`start_row`/`bookmark` fetch path. A live cursor (keyset, mixed, dynamic) sends
`anchor` + `anchor_key` (+ `offset` for `RELATIVE`/negative `ABSOLUTE`) and
`max_rows`/`max_bytes`; `start_row` is ignored when `anchor` is not
`UNSPECIFIED`.

- `AFTER`: the next up-to-`max_rows` rows strictly after `anchor_key` in the
  current result order; an empty anchor starts at the first row. For keyset
  and mixed inside the window, holes occupy positions and are returned as
  holes; for dynamic, deleted rows are absent.
- `BEFORE`: the up-to-`max_rows` rows immediately before `anchor_key`, returned
  in result order; an empty anchor starts at the last row.
- `FIRST`/`LAST`: the first rowset, or the last complete rowset (the
  reference's `LastResultRow - RowsetSize + 1`), of the current result order;
  a result shorter than one rowset starts at row 1.
- `ABSOLUTE`: `start_row > 0` selects that 1-based row in the current result
  order (holes count for keyset); `offset < 0` selects the `|offset|`-th row
  from the end. `SQL_FETCH_ABSOLUTE 0` is host-local before-start (unchanged).
  For mixed and dynamic an absolute fetch is not atomic: the sidecar resolves
  it as fetch-first then relative, as the reference allows; positions are
  exact only inside the current keyset window (mixed), and `first_row`/
  `row_count` are reported 0 (unknown) outside it.
- `RELATIVE`: move `offset` rows from the row identified by `anchor_key`;
  offset 0 refetches the rowset starting at the anchor row. When the anchor row
  is absent (dynamic deletion), the sidecar resolves it by its former order
  position (from the key or its retained ordered keys): `offset >= 0` starts at
  the first row after it (offset 0 included), `offset < 0` at the last row
  before it; past either end is an empty page. An anchor key not in the
  retained current/last-delivered rowset is a protocol error (`HY000`).
- **Anchor key per orientation.** The host sets `anchor_key` to the key of a
  row in its buffered page: `AFTER` sends the last row's key (empty before the
  first fetch, which starts at the first row); `BEFORE` and `RELATIVE` send
  the first row's key (empty before the first fetch: `BEFORE` starts at the
  last row, `RELATIVE` from the first row). `FIRST`, `LAST`, and `ABSOLUTE`
  send no anchor key; `ABSOLUTE` uses `start_row` or a negative `offset`.
- For keyset and mixed, the sidecar maps an anchor to the keyset position;
  requesting a position outside the current mixed keyset window re-anchors
  dynamically (the reference's mixed-cursor rule) and builds a new window at
  the requested position. For dynamic, every fetch re-evaluates the result set
  in the sidecar's deterministic order, capped by `row_limit`.

**Page fields.** `Page.first_row` and `Page.row_count` keep their meaning when
known: `first_row` is the 1-based position of `rows[0]` in the current result
order (for an empty page, where it would start); `row_count` is the total rows
in the current result order. For a full keyset both are exact; for mixed and
dynamic the sidecar reports them only when it can determine them cheaply, and
otherwise reports `0` (unknown). `has_more` means rows remain after this page
in result order (same as static). The host uses `first_row`/`row_count` when
nonzero and treats the position as unknown otherwise (`SQL_ATTR_ROW_NUMBER`
reports 0, as the reference allows).

**Position resolution for `SQLSetPos` on live cursors.** The host keeps one
buffered `Page`. When the target rowset element is in the buffered page, the
host sends `row_key` (and `row_number` for diagnostics). When the target rowset
element is outside the buffered page (a block rowset that spans pages), the
host sends `row_number` = the 1-based absolute position in the current result
order, and the sidecar resolves the row from its retained cursor state (the
keyset order, or the retained last-delivered rowset for mixed/dynamic). For
expected values: when the target is in the buffered page, the host sends the
`Row.version`/cells from that row; otherwise the sidecar compares against the
version/cells it last delivered for that row in the current rowset (retained,
bounded by rowset size). The host keeps no rowset map.

### 4. Change detection and status mapping

**Static.** Unchanged: the snapshot is insensitive; `Row.change` is
`UNSPECIFIED` (or absent) and the status array is `SUCCESS`/`SUCCESS_WITH_INFO`/
`ERROR`/`NOROW` (ADR 0010 decision 5). Positioned updates via `SQLSetPos`
mutate the snapshot in place as today. Static own-change status detection
(`SQL_ROW_UPDATED`/`SQL_ROW_DELETED`) remains deferred
(`DEF-2026-12-07-static-cursors-do-not-detect-their-own-c`).

**Keyset-driven (and mixed inside the window).** Membership and order are
fixed by the keyset; values are read live by key on each fetch and refresh.

- A key whose row no longer exists, or whose key values changed, is a hole:
  the row is returned with `change = ROW_CHANGE_DELETED`, empty `cells`, and
  its `key`; it keeps its position in the rowset. Own deletes keep the key and
  are reported this way (the reference's "detects its own deletes" option).
- A key whose current version differs from the version last delivered for
  that key is returned with the current cells, `change = ROW_CHANGE_UPDATED`,
  and the current version; the recorded version updates to the current one.
  The baseline at keyset creation is the version at creation, so an update
  between open and the first fetch is reported `UPDATED` on first fetch — a
  driver-defined choice (the reference defines `SQL_ROW_UPDATED` relative to
  the last fetch, not a never-fetched row).
- A key whose version matches the recorded version is `UNSPECIFIED`
  (unchanged).
- Inserts by others never appear (no key in the keyset). Own inserts are out
  of scope here (`SQL_ADD`/`SQLBulkOperations` are ADR 0040); when they land, a
  key added for an own insert is returned with `ROW_CHANGE_ADDED`.
- Own updates and deletes through `SQLSetPos` change the underlying row; the
  keyset keeps the key, so a later fetch reports `UPDATED` or `DELETED`
  (own changes detected; `SQL_SS_UPDATES | SQL_SS_DELETIONS` in section 7).

**Dynamic.** Every fetch re-evaluates membership, order, and values in the
sidecar's deterministic order (for example a unique-key `ORDER BY` re-query),
capped by `row_limit`. The sidecar retains the version last delivered for each
row of the current/last-delivered rowset window (bounded by rowset size).

- A returned row whose key was previously delivered with a different version
  is `ROW_CHANGE_UPDATED` (and the recorded version updates).
- A returned row not previously delivered is `UNSPECIFIED` (the status array
  reports `SQL_ROW_SUCCESS`; the reference does not report another cursor's
  insert as `SQL_ROW_ADDED`).
- Deleted rows are absent; `ROW_CHANGE_DELETED` is never returned for a
  dynamic row.
- `ROW_CHANGE_ADDED` is reserved for an own insert through `SQLSetPos SQL_ADD`
  or `SQLBulkOperations` (ADR 0040).

**Mixed.** Inside the keyset window the keyset rules apply (holes, `UPDATED`,
`DELETED`); outside it the dynamic rules apply (absent rows, no holes,
`UPDATED` for changed values, no `DELETED`). Re-anchoring builds a new keyset
window. A row re-entering a window is `UPDATED` when its version differs from
its retained last-delivered version (the sidecar retains last-delivered
versions for the current keyset window and the last-delivered rowset window,
bounded); beyond those windows re-entry is a first delivery (`UNSPECIFIED`).

**Status array mapping (host).** For each row of a fetched rowset:

| `Row.change` | Row status | Bound buffers / `SQLGetData` |
|---|---|---|
| `UNSPECIFIED` (or absent) | `SQL_ROW_SUCCESS`, or `SQL_ROW_SUCCESS_WITH_INFO` on a bound-conversion warning | written as today |
| `ROW_CHANGE_UPDATED` | `SQL_ROW_UPDATED` | written with the current cells |
| `ROW_CHANGE_DELETED` | `SQL_ROW_DELETED` | not written; `SQLGetData` is `HY109`; the row counts toward rows fetched |
| `ROW_CHANGE_ADDED` | `SQL_ROW_ADDED` | written with the current cells |
| conversion/fetch failure | `SQL_ROW_ERROR` | existing warning/error diagnostics |

The reference conflicts on `SQL_ROW_ADDED`: the keyset-driven page says a
keyset cursor returns `SQL_ROW_ADDED` for rows it detects as inserted, while
the `SQLFetch` footnote says `SQL_ROW_ADDED` is returned by `SQLBulkOperations`
only and not set by `SQLFetch`/`SQLFetchScroll`. The fetch status for own
inserts is deferred to ADR 0040's implementation (which owns `SQL_ADD` and
`SQLBulkOperations`) and recorded as a reference conflict; this ADR reserves
`ROW_CHANGE_ADDED` and the mapping above.

A hole with status `SQL_ROW_DELETED` that a later `SQLSetPos` targets is
`HY109` and its status becomes `SQL_ROW_ERROR` (existing validation step 7).
The existing per-row diagnostic rules (`01S01` first record for
`SQLExtendedFetch`, `SQL_SUCCESS_WITH_INFO` when a row warns or errors) are
unchanged.

### 5. Concurrency and updatability model

**Native positioned operations.** `SQLSetPos` `SQL_POSITION` stays host-local.
`SQL_REFRESH`, `SQL_UPDATE`, and `SQL_DELETE` send `SetPosRequest` when the
sidecar advertises 11 (static or live). The host addresses the target row by
its 1-based rowset position (`RowNumber`):

- static: `row_number` = absolute snapshot row (existing); expected
  version/values come from the target row of the buffered page;
- live: `row_key` when the target row is in the buffered page, else
  `row_number` resolved by the sidecar (section 3); expected version/values
  from the buffered page row when present, else the sidecar's last-delivered
  record for that row in the current rowset.

**Concurrency per operation.**

- `SQL_CONCUR_READ_ONLY`: `UPDATE`/`DELETE` are `HY092` (unchanged).
- `SQL_CONCUR_LOCK`: the request carries `concurrency = UNSPECIFIED` and no
  expected fields; the sidecar locks the row for the operation and applies it
  unconditionally. A row that is gone or a keyset hole is `HY109`; a lock
  failure is `42000`; the row status becomes `SQL_ROW_ERROR`.
- `SQL_CONCUR_ROWVER` (requires 27 + 6 + 11): `concurrency = ROWVER` and
  `expected_version` = the `Row.version` last delivered for the target row.
  The sidecar compares it with the current row's version in the same
  operation; a mismatch or a missing row performs no change and replies
  `SUCCESS_WITH_INFO`/`01001`/`affected_rows = 0`. For a static cursor the
  expected version is the snapshot row's version and the sidecar compares it
  with the underlying row's current version (the snapshot's cached version and
  cells are updated by `SQL_REFRESH`).
- `SQL_CONCUR_VALUES` (requires 27 + 6 + 11): `concurrency = VALUES` and
  `expected_values` = every result column's cell from the last delivered row
  (the values last delivered to the application, not the application's
  modified bound buffers). The sidecar compares each expected cell with the
  current row's cell before applying the update or delete; any mismatch or a
  missing row performs no change and replies
  `SUCCESS_WITH_INFO`/`01001`/`affected_rows = 0`. Comparison is
  driver-defined in the typed `Value` representation: NULL equals NULL;
  integer and bit by value; decimal by numeric value (`1.0` equals `1.00`);
  approximate by IEEE-754 bit pattern; text, binary, and timestamp by exact
  bytes (trailing spaces significant). If the encoded request would exceed
  `MAX_MESSAGE_SIZE`, the host returns `SQL_ERROR`/`HY000` without sending
  (the existing host-built oversize rule), leaving the session usable.
- On a `01001` reply the host returns `SQL_SUCCESS_WITH_INFO` with `01001`,
  sets the target row's status to `SQL_ROW_ERROR`, sets `SQL_DIAG_ROW_NUMBER`,
  and leaves the buffered row and the sidecar row unchanged.
- On a successful `SQL_UPDATE` from a live-capable sidecar the reply carries a
  one-row `Page` with the updated row (new cells, key, and version); the host
  splices that row into the target row's slot of the buffered page when the
  page covers it (`replace_rowset_row`) so a following
  `SQL_CONCUR_ROWVER`/`VALUES` operation uses the fresh token, leaving the
  page metadata (`first_row`/`row_count`/`has_more`) and the current position
  unchanged. Installing the fresh token after `SQL_UPDATE` is driver-defined
  (the reference states that `SQLFetchScroll` updates the optimistic values on
  each fetch/refetch and that `SQL_REFRESH` might update them). A static-only
  reply keeps the existing shape (`affected_rows = 1`, no page). On success
  the row status is `SQL_ROW_UPDATED`; on `SQL_DELETE` it is
  `SQL_ROW_DELETED` (and a keyset cursor keeps the key, so the next fetch
  shows the hole).
- `SQL_REFRESH`: the sidecar returns the current row as a one-row `Page`
  (cells, key, version, change); the host splices it into the target row's
  slot, writes bound buffers, sets status `SQL_ROW_SUCCESS` (or
  `SQL_ROW_SUCCESS_WITH_INFO` on a conversion warning), and updates its cached
  version/values for optimistic concurrency. A deleted/missing row is `HY109`
  and status `SQL_ROW_ERROR`. A refresh does not change a `SQL_ROW_DELETED`
  element for a keyset hole (validation rejects it with `HY109` before any
  request). For a dynamic cursor a refresh of a row that is no longer in the
  result set is `HY109`. For a static cursor the refresh replaces the snapshot
  row and its cached version/cells.
- The single-row validation order of ADR 0010 decision 13 is kept: state
  `HY010`/`24000`; unknown operation/lock `HY092`; `SQL_ADD` and
  `SQL_LOCK_EXCLUSIVE`/`UNLOCK` `HYC00`; forward-only `HY109`; no positioned
  rowset `24000`; `RowNumber = 0` `HY109` (`SQL_POSITION`) or `HYC00` (other
  operations); `RowNumber` past the rowset `HY107`; deleted/unfetched target
  `HY109`; `UPDATE`/`DELETE` at read-only `HY092`; no `supports_set_pos`
  `HYC00`; no updatable column `21S02`; per-column length/indicator `HY090`/
  `HYC00`.
- Multirow `RowNumber = 0` and `SQL_ADD` remain ADR 0040's scope; this ADR
  only extends the single-row path.

### 6. `SQL_ATTR_SIMULATE_CURSOR`

`SQL_ATTR_SIMULATE_CURSOR` becomes host-owned (ADR 0012 pass-through list
loses it) and keeps the existing state gates (open cursor `24000`, prepared
`HY011`). Values are `SQL_SC_NON_UNIQUE` (0), `SQL_SC_TRY_UNIQUE` (1), and
`SQL_SC_UNIQUE` (2, the default); any other value is `HY024`.

This driver executes no positioned SQL statements (`WHERE CURRENT OF`); its
positioned update/delete path is `SQLSetPos`, which the sidecar applies
natively by row identity. It therefore never simulates positioned statements
with searched SQL, and it treats `SQLSetPos`-native positioned operations as
the reference's "data source provides native SQL support for positioned update
and delete statements" condition (a driver-defined equivalence, since the
reference's clause speaks of native SQL statements). The capability gate is
`positioned_operations` (6 + 11), the same gate as `SQL_CONCUR_LOCK`:

- **With `positioned_operations`:** setting `SQL_SC_UNIQUE` succeeds as-is
  (`SQL_SUCCESS`); setting `SQL_SC_TRY_UNIQUE` or `SQL_SC_NON_UNIQUE` returns
  `SQL_SUCCESS_WITH_INFO`/`01S02` and substitutes `SQL_SC_UNIQUE` (read back
  `SQL_SC_UNIQUE`), because the native operation always affects at most the
  addressed row. The reference requires `SQL_SUCCESS_WITH_INFO` for the
  relaxed levels under native support and lists `SQL_ATTR_SIMULATE_CURSOR`
  among the attributes whose values the driver may substitute; the substituted
  read-back value is a driver-defined choice. The substitute is restored on
  cursor close.
- **Without `positioned_operations`** (no positioned update/delete path): the
  driver cannot simulate either, so any set is `SQL_ERROR`/`HYC00` (today's
  behavior).
- `SQL_CA2_SIMULATE_UNIQUE`, `SQL_CA2_SIMULATE_TRY_UNIQUE`, and
  `SQL_CA2_SIMULATE_NON_UNIQUE` stay clear: the reference defines them for
  *simulated* positioned statements, which this driver never executes.
- A no-live sidecar advertising 6 + 11 therefore changes from the forwarded
  `HYC00` to the host-owned behavior above (section 11); sidecars without 11
  are unchanged.

Simulating positioned SQL statements by generating searched `UPDATE`/`DELETE`
is deferred (section 9); if a later ADR adds `WHERE CURRENT OF`, it defines
that simulation.

### 7. `SQLGetInfo` values (amends ADR 0010 decision 8)

The values stay host-local and connection-scoped, derived from the hello
capabilities. Without `supports_live_cursors = 27`, the values are ADR 0010
section 8 except for one correction: `SQL_STATIC_CURSOR_ATTRIBUTES1` includes
`SQL_CA1_POS_POSITION` whenever static is supported (the host-local
`SQL_POSITION` works without `supports_set_pos`); the `POS_UPDATE`,
`POS_DELETE`, `POS_REFRESH`, and `LOCK_NO_CHANGE` bits still require
`supports_set_pos` (and static). With 27 (which implies 6):

| InfoType | Value |
|---|---|
| `SQL_SCROLL_OPTIONS` | `SQL_SO_FORWARD_ONLY \| SQL_SO_STATIC \| SQL_SO_KEYSET_DRIVEN \| SQL_SO_DYNAMIC \| SQL_SO_MIXED` (`0x1F`) |
| `SQL_SCROLL_CONCURRENCY` | `SQL_SCCO_READ_ONLY`, plus `SQL_SCCO_LOCK` when 6 + 11, plus `SQL_SCCO_OPT_ROWVER \| SQL_SCCO_OPT_VALUES` when 27 + 6 + 11 (`0xF` with positioned operations, `0x1` without) |
| `SQL_FETCH_DIRECTION` | unchanged (static's `0x3F` plus `SQL_FD_FETCH_BOOKMARK` when bookmarks; live adds no new orientation bit) |
| `SQL_STATIC_SENSITIVITY` | `SQL_SS_UPDATES \| SQL_SS_DELETIONS` (`0x6`) when 27 + 6 + 11, else `0` (own updates visible: keyset re-read by key, static snapshot mutated in place; own deletes detected: the keyset keeps the key and reports a `SQL_ROW_DELETED` hole; `SQL_SS_ADDITIONS` clear until own inserts land; the static status-array flags remain deferred) |
| `SQL_ROW_UPDATES` | `"Y"` (keyset/mixed detect any user's updates since last fetch) |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES1` | `SQL_CA1_NEXT` (unchanged) |
| `SQL_FORWARD_ONLY_CURSOR_ATTRIBUTES2` | unchanged (`READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG`) |
| `SQL_STATIC_CURSOR_ATTRIBUTES1` | `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus `BOOKMARK` with bookmarks, plus `POS_UPDATE \| POS_DELETE \| POS_REFRESH \| LOCK_NO_CHANGE` when 6 + 11 |
| `SQL_STATIC_CURSOR_ATTRIBUTES2` | `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| CRC_EXACT`, plus `LOCK_CONCURRENCY` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 27 + 6 + 11; no `SIMULATE_*` |
| `SQL_KEYSET_CURSOR_ATTRIBUTES1` | `0` without 27; otherwise `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus `POS_UPDATE \| POS_DELETE \| POS_REFRESH \| LOCK_NO_CHANGE` when 6 + 11; never `BOOKMARK` or `SELECT_FOR_UPDATE` |
| `SQL_KEYSET_CURSOR_ATTRIBUTES2` | `0` without 27; otherwise `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| SENSITIVITY_UPDATES`, plus `LOCK_CONCURRENCY` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 27 + 6 + 11; no `SENSITIVITY_DELETIONS` (holes are kept), no `SENSITIVITY_ADDITIONS`, no CRC, no `SIMULATE_*` |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES1` | `0` without 27; otherwise `NEXT \| ABSOLUTE \| RELATIVE \| POS_POSITION`, plus the `POS_*`/`LOCK_NO_CHANGE` bits when 6 + 11; never `BOOKMARK` or `SELECT_FOR_UPDATE` |
| `SQL_DYNAMIC_CURSOR_ATTRIBUTES2` | `0` without 27; otherwise `READ_ONLY_CONCURRENCY \| MAX_ROWS_SELECT \| MAX_ROWS_CATALOG \| SENSITIVITY_UPDATES \| SENSITIVITY_DELETIONS \| SENSITIVITY_ADDITIONS`, plus `LOCK_CONCURRENCY` when 6 + 11, plus `OPT_ROWVER_CONCURRENCY \| OPT_VALUES_CONCURRENCY` when 27 + 6 + 11; no CRC, no `SIMULATE_*` |
| `SQL_BOOKMARK_PERSISTENCE` | `0` (bookmarks remain static-only) |
| `SQL_CURSOR_COMMIT_BEHAVIOR` / `SQL_CURSOR_ROLLBACK_BEHAVIOR` | `SQL_CB_PRESERVE` (unchanged) |

The `SQL_CA2_SENSITIVITY_*` definitions in the reference are about a dynamic
cursor: additions visible and scrollable to; deletions no longer available and
leaving no hole; updates visible on return. Keyset-driven sets only
`SENSITIVITY_UPDATES` (additions by others are invisible; deletions leave
holes and are detected as `SQL_ROW_DELETED`); dynamic sets all three. A sidecar
that advertises 27 without `positioned_operations` reports the live cursor
types read-only (no `LOCK_CONCURRENCY`, no `OPT_*_CONCURRENCY`, no
`SQL_SCCO_LOCK`/`OPT_*`, `SQL_STATIC_SENSITIVITY` 0).

### 8. Host/sidecar split, memory bounds, and lifetime

- **Host.** Owns attribute consistency, implied changes, substitution, and
  restore; state gates; `SQL_ATTR_SIMULATE_CURSOR` policy; orientation
  resolution (existing static position engine; anchor-key bookkeeping for live
  cursors); row-status mapping; SQLSTATEs; `SQLGetInfo`; choosing the
  `SetPosRequest` concurrency and expected fields. The host keeps one buffered
  `Page` plus the current rowset position/anchor keys; it keeps no per-row map
  of the result set. Expected values for `SQL_CONCUR_VALUES` come from the
  buffered page row when the target is in it.
- **Sidecar.** Owns row keys and versions, keyset storage (key + baseline
  version, at most `MAX_KEYSET_SIZE` for an explicit window; a full keyset is
  bounded by `row_limit` and the sidecar cap), live value lookup, change
  detection, dynamic re-evaluation, mixed window re-anchoring, retained
  ordered keys and last-delivered versions for the current/last-delivered
  rowset window (bounded by rowset size), and the atomic conditional
  update/delete.
- **`row_limit`.** `SQL_ATTR_MAX_ROWS` is sent at execute and caps the result
  set for every cursor type; dynamic and mixed re-evaluation considers only the
  first `row_limit` rows of the underlying order, so membership never exceeds
  the limit.
- **Failure.** A 27 sidecar serves keyset/dynamic for every result set it
  materializes; a resource failure (keyset memory, no deterministic order) is
  `HY001` at execute and the host surfaces it. A per-result-set failure is not
  a cursor-type substitution with `01S02`: substituting at execute would
  require re-executing a possibly side-effecting statement after a failed
  execute (recorded deviation, section 11). A `01001` reply is a warning, not
  a transport or protocol error; a malformed reply is `HY000`.
- **Lifetime.** Keyset, keyset window, dynamic cursor state, and retained
  rowset state live per statement like the static snapshot: replaced by the
  next execute or prepare; released by `free_cursor`
  (`SQLCloseCursor`/`SQLFreeStmt(SQL_CLOSE)`), `free_stmt`, `free_connect`, and
  `free_env` (ADR 0010 decision 9).
- **Frames.** All pages remain bounded by `max_rows`/`max_bytes` and the
  64 MiB frame cap; keys and versions are small opaque tokens carried on each
  `Row`. A `SetPosRequest` whose `expected_values` would exceed the frame bound
  is `SQL_ERROR`/`HY000` without sending (section 5).

### 9. Deferred and out of scope

These deviations and deferred items are recorded in the phase-9 spec and
section 11; none blocks the decisions above. No new `docs/deferred/open.md`
entry is added: own inserts belong to ADR 0040, static own-change detection is
the existing open `DEF-2026-12-07-static-cursors-do-not-detect-their-own-c`,
and the remaining items are permanent design deviations or follow-up slices of
this ADR (section 10):

- Keyset, mixed, and dynamic **bookmarks**: bookmarks stay static-only
  (`SQL_BOOKMARK_PERSISTENCE` 0); live cursors behave like forward-only:
  column 0 fetch writes `SQL_NULL_DATA`, `SQL_FETCH_BOOKMARK` is `HY106`
  (documented deviation: the reference's `HY106` row names forward-only or
  non-scrollable cursors), `Row.bookmark` is 0, `SQL_CA1_BOOKMARK` stays clear.
- Static-cursor detection of its own updates/deletes/inserts
  (`DEF-2026-12-07-static-cursors-do-not-detect-their-own-c`); static statuses
  stay `SUCCESS`/`SUCCESS_WITH_INFO`/`ERROR`/`NOROW`.
- `SQL_ROW_ADDED`/`ROW_CHANGE_ADDED` from own inserts: `SQL_ADD` and
  `SQLBulkOperations` are ADR 0040's scope; this ADR reserves the value and
  the keyset key-add rule, and records the reference conflict on the fetch
  status.
- Multirow `SQLSetPos` (`RowNumber = 0`), the row operation array, and
  data-at-execution columns (ADR 0040).
- Positioned SQL statements (`WHERE CURRENT OF`) and simulating them with
  searched `UPDATE`/`DELETE` (`SQL_SC_TRY_UNIQUE`/`SQL_SC_NON_UNIQUE` as real
  simulation levels); `SQL_ATTR_SIMULATE_CURSOR` reports native uniqueness
  (section 6).
- Exact row counts and `01S06` for mixed/dynamic when the sidecar cannot count
  cheaply; `Page.row_count = 0` and `SQL_ATTR_ROW_NUMBER` 0.
- Per-row diagnostic ordering beyond `01S01`
  (`DEF-2026-12-07-per-row-diagnostic-ordering-beyond-01s01`).
- A sidecar-side optimization for dynamic cursors beyond a deterministic
  re-evaluation (for example a selective index); the wire contract does not
  depend on it.

### 10. Implementation follow-up

This task is docs-only: it writes this ADR, the grill notes, the phase-9 spec
update (the task's fixture commit), and resolves the two DEF entries by design
(the task's implemented commit). Implementation is separate queued work:

1. **Host + wire + mock (Slice 1).** Proto fields and enums; the two hello
   bits; capability plumbing in `crates/flex-odbc-server/src/capability.rs`,
   `router.rs` (`hello()`), and `tests.rs`, plus the exhaustive hello literals
   in `sdk/src/sidecar.rs`, `sdk/src/ipc/grpc.rs`, and any test/helper literal
   (`SidecarCapabilities`, `HelloResponse`); the new ODBC constants in
   `sdk/src/odbc/mod.rs` (`SQL_SO_KEYSET_DRIVEN`/`DYNAMIC`/`MIXED`,
   `SQL_SCCO_OPT_ROWVER`/`OPT_VALUES`,
   `SQL_CA2_OPT_ROWVER_CONCURRENCY`/`OPT_VALUES_CONCURRENCY`,
   `SQL_CA2_SENSITIVITY_ADDITIONS`/`DELETIONS`/`UPDATES`,
   `SQL_SS_UPDATES`, `SQL_SS_DELETIONS`, `SQL_CA2_SIMULATE_UNIQUE`,
   `SQL_SC_NON_UNIQUE`/`TRY_UNIQUE`/`UNIQUE`, and the `SQL_CA1_POS_*`/
   `LOCK_NO_CHANGE` bits where absent); `CursorType`/`CursorCapabilities`/
   `StatementAttributes` (types, implied changes, substitution, `MAX_KEYSET_SIZE`,
   `HY107`, `SQL_ATTR_SIMULATE_CURSOR` host-owned and in `owns()`, the
   static+LOCK sensitivity correction, `INSENSITIVE` setting `READ_ONLY`, the
   `keyset_size == 0` open-cursor guard); the live fetch engine and status
   mapping; `SetPosRequest` key addressing and conditional concurrency
   (`01001`); `SQLGetInfo` values; the mock sidecar's live mode (in-memory
   keys/versions/keysets), its `SIMULATE_CURSOR` branch (now unreachable from a
   new host) and capability literal; conformance tests plus the phase-9 spec
   scenarios; the phase-5 `sql-attributes.md` and phase-11
   `server-sdk-router.md` expectations affected by the corrections.
2. **Samples (Slice 2).** Rust, C#, and Java sample sidecars: row keys and
   versions, keyset/dynamic/mixed over their in-memory data, conditional
   `SetPos`, and the new hello bit; cross-implementation tests.
3. **Static+LOCK correction tests (Slice 3).** Update every existing test and
   spec expectation that changes: `INSENSITIVE` with `SQL_CONCUR_LOCK` reads
   back `UNSPECIFIED` on sidecars that keep LOCK (static + 6 + 11 or live +
   11; incapable sidecars keep `INSENSITIVE` on the read-only substitute);
   `SQL_ATTR_CURSOR_SENSITIVITY = INSENSITIVE` resets concurrency to
   `READ_ONLY`; static `ATTRIBUTES1` includes `SQL_CA1_POS_POSITION` with
   static support; `SQL_ATTR_SIMULATE_CURSOR` succeeds on 6 + 11 sidecars;
   `SQL_ATTR_KEYSET_SIZE = 0` on an open cursor keeps the installed size.
4. **Docs.** `docs/developer/sidecar-guide.md` capability table and cursor
   sections, `docs/developer/odbc-support.md`,
   `docs/developer/conformance-matrix.md`, and the phase-9 spec's
   permanent-deviation notes once the capability is implemented. Lanes cannot
   edit `.claude/`; Slice 4 prepares operator-applied drafts under
   `docs/agent-changes/` for the wire rule (new capability bits and field
   shapes) and the ODBC behavior rule (cursor attributes, sensitivity matrix,
   SQLGetInfo values), following `docs/agent-changes/bulk-operations-wire-rule.md`.

The phase-9 spec update in this PR states the capability-gated behavior and
names these slices; it does not change any shipped expectation for a sidecar
without `supports_live_cursors` beyond the corrections listed in section 11.

### 11. Behavior changes for sidecars without `supports_live_cursors` and recorded deviations

The host-side corrections apply regardless of 27:

- A static cursor with `SQL_CONCUR_LOCK` reads back `SQL_SENSITIVITY_UNSPECIFIED`,
  not `INSENSITIVE` (only where the sidecar keeps LOCK: static + 6 + 11).
- `SQL_ATTR_CURSOR_SENSITIVITY = INSENSITIVE` sets concurrency to
  `SQL_CONCUR_READ_ONLY`; `SQL_ATTR_CURSOR_SCROLLABLE = SCROLLABLE` no longer
  forces `INSENSITIVE` over an updatable concurrency.
- `SQL_STATIC_CURSOR_ATTRIBUTES1` includes `SQL_CA1_POS_POSITION` whenever
  static is supported (6), even without 11.
- A sidecar advertising 6 + 11 gets the host-owned `SQL_ATTR_SIMULATE_CURSOR`
  behavior (UNIQUE `SQL_SUCCESS`, relaxed levels `SQL_SUCCESS_WITH_INFO`/
  `01S02` with UNIQUE read-back) instead of the forwarded `HYC00`.

Everything else for a no-live sidecar is unchanged: keyset/dynamic substitute
static or forward-only (`01S02`); `SENSITIVE` is `HYC00`; positive keyset sizes
substitute 0 (`01S02`); `ROWVER`/`VALUES` substitute `LOCK` (6 + 11) or
`READ_ONLY` (`01S02`); keyset/dynamic `SQLGetInfo` masks stay 0;
`SQL_STATIC_SENSITIVITY` stays 0; `SQL_ROW_UPDATES` stays `"N"`; bookmarks stay
static-only.

**Recorded reference conflicts and deviations.** (a) Read-only keyset/dynamic
read back `UNSPECIFIED`, not `INSENSITIVE` (the table's `READ_ONLY` row
conflicts with the `SQL_INSENSITIVE` definition). (b) A per-result-set live
failure is `HY001`/`HY000`, not a `01S02` cursor-type substitution. (c) `01S06`
is not produced for mixed/dynamic cursors whose row count is unknown (the host
emits it only when `first_row`/`row_count` are reported; the sidecar returns a
partial page at row 1 or an empty page → `SQL_NO_DATA`). (d) The fetch status
for own inserts (`SQL_ROW_ADDED`) follows the keyset page or the `SQLFetch`
footnote — the reference contradicts itself; deferred to ADR 0040. (e)
`SQL_FETCH_BOOKMARK` on a live cursor is `HY106` (the reference's `HY106` row
names forward-only/non-scrollable). (f) Static own-change statuses remain
deferred. (g) The post-`SQL_UPDATE` fresh-token splice, the open-to-first-fetch
`SQL_ROW_UPDATED` baseline, and the `SQL_ATTR_SIMULATE_CURSOR` UNIQUE read-back
are driver-defined choices.

## Alternatives considered

- **Host-side row versions and change comparison.** The host would retain
  versions/cells for every row it has seen to detect changes and compare at
  update time. Rejected: O(result set) host memory (violates ADR 0010
  decision 9), and a host-side comparison before a separate update request is
  racy. The sidecar holds the keyset and compares atomically.
- **Host-side simulation of dynamic cursors by re-executing SQL.** The
  reference's simulation re-runs an ordered `SELECT` with key predicates. The
  host does not own SQL dialect or data; the sidecar owns both. The sidecar may
  implement dynamic that way internally; the wire contract stays key-anchored.
- **A new request message per cursor type or per concurrency mode.** Rejected:
  extending the existing `execute`/`exec_direct`/`fetch`/`set_pos` messages
  keeps the envelope and governed-request counts unchanged and is strictly
  additive.
- **Separate hello bits for keyset, dynamic, and row versions.** Rejected:
  the three cursor types share one row-identity/version/change-detection
  implementation; a sidecar that cannot key rows cannot serve any of them.
  Optimistic concurrency reuses `supports_set_pos` plus the live contract.
- **Host-generated searched `UPDATE`/`DELETE` for `SQL_ATTR_SIMULATE_CURSOR`.**
  Rejected for this ADR: the host has no table/key metadata or SQL generator,
  `SQLSetPos` is native, and `WHERE CURRENT OF` is not executed. Deferred if
  positioned SQL statements are added.
- **Reading back `INSENSITIVE` for read-only keyset/dynamic cursors.** The
  consistency table's `READ_ONLY` row says `INSENSITIVE`, but a keyset or
  dynamic cursor observes live changes, contradicting the reference's
  definition of an insensitive cursor. Chosen: `UNSPECIFIED`, recorded as a
  documented reference conflict.
- **Treating `SQL_CONCUR_LOCK` as keeping a static cursor insensitive.** ADR
  0010 decision 13 did this; the reference forbids an insensitive cursor from
  being updatable. Corrected to `UNSPECIFIED`.
- **Substituting an unsupported live cursor type at execute with `01S02`.**
  Rejected: it requires re-executing a possibly side-effecting statement after
  a failed execute; the 27 contract makes the sidecar serve every result set
  it materializes, with `HY001` on resource failure.
- **Gating `SQL_ATTR_SIMULATE_CURSOR` on `supports_live_cursors`.** Rejected:
  positioned update/delete exists with static + `supports_set_pos` today; the
  attribute is meaningful whenever positioned operations are native.

## Consequences and risks

- **No-live sidecars.** Unchanged except the four corrections in section 11;
  the mock's set-pos mode (6 + 11) and existing expectations are updated in
  Slice 1/3.
- **Recorded reference conflicts and deviations.** Listed in section 11; the
  phase-9 spec repeats them under "Recorded deviations and reference
  conflicts".
- **Capability-gated behavior is testable both ways.** The conformance suite
  exercises the no-live substitutions and the live-capable scenarios with the
  mock's live mode in Slice 1.
- **Keyset memory is bounded.** `MAX_KEYSET_SIZE = 65_535` bounds a mixed
  window; a full keyset (`keyset_size = 0`) is bounded by `row_limit` and the
  sidecar cap, and an over-cap sidecar returns `HY001` at execute. Retained
  rowset state (ordered keys, last-delivered versions) is bounded by the rowset
  size.
- **Dynamic cursors require a deterministic order.** The sidecar owns it (the
  samples use their in-memory row order or a unique-key order); a failure is
  `HY001`.
- **Opaque tokens cross the wire.** `Row.key` and `Row.version` are
  driver-defined byte strings derived from data identity/versions; they carry
  no credentials and are not logged (same logging rules as cells).
- **ADR 0040 interplay.** `RowChange::ADDED` and the keyset own-insert rule
  are defined here but produced by ADR 0040's `SQLSetPos SQL_ADD` /
  `SQLBulkOperations`; `BulkRowResult.row = 5` reuses `Row`. Field numbers do
  not collide today (0040: Request 46, HelloRequest 18, HelloResponse 25,
  OperationResponse 14; implemented `supports_browse_connect = 19/26`; 0041:
  HelloRequest 20, HelloResponse 27, existing message extensions); if 0040
  adds `SetPosRequest`/`Row` fields, 0041 shifts.
- **The DEF entries resolve by design, not by shipped behavior.** The archive
  records the ADR resolution and the implementation follow-up; the capability
  remains absent until Slices 1-2 land.

## Implementation status

Design only (Status Proposed). No host, mock, sample, or proto code changes in
this PR. The task's fixture commit updates the phase-9 spec
(`sql-fetch-scroll.md`, `sqlsetpos.md`) with the capability-gated expectations
and the follow-up slices; the task's implemented commit adds this ADR, the
grill notes, and the `docs/deferred/` resolution.
