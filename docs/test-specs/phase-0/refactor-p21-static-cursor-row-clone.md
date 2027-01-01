# Static cursor rowset double clone removal (Phase 0, tooling)

Plan task: `P21` — "Static cursor rows are cloned twice per row" (task
`P21`, branch `feat/p21-static-cursor-row-clone`). Finding:
`docs/audits/performance/agreed-findings.md` section "### P21", lines 1314-1344;
tracking item `docs/tracking/items/2026-12/P21.md`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a
behavior-preserving refactor with no ODBC behavior, SQLSTATE, diagnostic, or
wire-protocol change. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, no `docs/archive/deferred/open.md` change, and no `.claude/`
write. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`proto/`, `samples/`, or scripts changes. The tester changes only this spec,
`test-harness/tests/static_rowset_clone.rs`, and
`test-harness/tests/positioned_row_clone.rs`; the coder implements the
single-first-row-copy static rowset in `sdk/src/odbc/result_set.rs` and
`sdk/src/odbc/ffi/statement/fetch.rs`, adds the required in-crate unit tests
in `sdk/src/odbc/result_set.rs`, and updates the P21 status in
`docs/audits/performance/agreed-findings.md` and the P21 tracking item.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Stop cloning every static rowset row.** `Cursor::next_rowset` for
   `CursorType::Static` currently calls `take_positioned_row` for every row of
   the rowset (`sdk/src/odbc/result_set.rs:940-953`), which deep-clones each
   page row into a fresh `Arc<Row>` (`:691-695`), stores it as `current`
   (`:701`), and drops it on the next row when the rowset continues. Copy only
   the **first row of the rowset** into `current` (at most one deep clone per
   rowset); rows after the first are read in place from the buffered page by
   index without cloning.
2. **`RowsetStep::Row` shape (pinned: index/source-enum design, not shared
   page handles).** `RowsetStep::Row` (`result_set.rs:474-481`) keeps its
   variant name and its `number` and `index` fields. Its row payload field
   becomes a source enum:
   `pub enum RowSource { Owned(Arc<Row>), Buffered(usize) }`.
   `RowSource::Owned` carries a shared row (the rowset's first row when
   `filled == 0`, or the current-row fallback outside the page);
   `RowSource::Buffered(page_index)` carries the buffered-page index for later
   page rows (`filled > 0`, `page_index = absolute - first_row`) and is
   resolved in place by the FFI in
   `sdk/src/odbc/ffi/statement/fetch.rs` (`write_forward_rows` at `:1640`,
   `serve_static_buffered_rows` at `:2380`), so `write_row`
   (`fetch.rs:136-156`, which takes `&ResultSet` and `&Row` and does not read
   cursor state) still receives the row cell data. The buffered page stays
   `Vec<Row>` (no per-row `Arc` allocation on page install). The public Cursor read
   surface (`current_row() -> Option<&Row>`, `row_number() -> usize`,
   `current_is_valid() -> bool`, `row_at(usize) -> Option<Row>`,
   `replace_rowset_row(Row, usize)`, `install_rowset_current(Row, usize)`,
   `mark_row_deleted(usize)`, `load_page_at(Page, usize)`) stays unchanged.
3. **`take_positioned_row` and `position_cursor_row` unchanged.** Keep the
   M12 single-clone behavior and the `Option<Arc<Row>>` signature of
   `take_positioned_row` (`result_set.rs:687-706`); `position_cursor_row`
   (`sdk/src/odbc/handles/statement.rs:2429-2441`, `.is_some()` at `:2435`)
   is unchanged.
4. **Observable behavior preserved.** Same rows, row numbers, indexes, row
   statuses, deleted/updated marks, `current_row()` after a fetch (first row
   of the rowset, installed by `fetch_static_scroll` at
   `fetch.rs:2305-2323`), page replacement, `SQLGetData`, `SQL_NO_DATA`, and
   `needs_page` / `static_rowset_buffered` results. No wire change; ADR 0010
   decisions 3 (position-addressed snapshot pages, `docs/adr/0010-scroll-fetch.md:169-267`)
   and 9 (host retains one page and only the rowset's first row for
   `SQLGetData`, `:484-507`) hold.
5. **Update P21 status.** Add the `- **Status.** fixed (<date>, task `P21`)`
   line to the P21 section in `docs/audits/performance/agreed-findings.md` after the
   Constraint bullet (`:1344`), matching the P20 pattern (`:1312`); the P21
   summary table row (`:228`) and the Grok-only row (`:2041`) have no status
   column and stay unchanged, as for P20/M12. Close
   `docs/tracking/items/2026-12/P21.md` (`state: resolved`,
   `status_text: resolved (<date>, task P21)`, updated date, and a
   `- Resolved (<date>, task P21): ...` bullet) and regenerate views with
   `.\scripts\update-tracking.ps1` (updates `docs/tracking/items.csv`).

Out of scope:

- No change to `take_positioned_row`'s signature or M12 behavior, nor to
  `row_at`, `replace_rowset_row`, `merge_rowset_row_in_place`,
  `install_rowset_current`, `mark_row_deleted`, `load_page_at`, `advance`,
  `finish`, `needs_page`, `static_rowset_buffered`, `contains_row`,
  `row_in_buffered_page`, `absorb`, or `from_page` observable behavior.
- No change to `write_row`, bound-column writing, conversion, row status
  writing, fetch-family tracking, `MAX_ROWS` handling, bookmarks, `SQLSetPos`,
  or cursor open/close semantics.
- No wire-protocol, sidecar, mock, sample, export-list, scenario, baseline,
  conformance, or dependency change; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md`; no `.claude/` writes.

## Base state (re-verified at branch base `64384d34`)

- `sdk/src/odbc/result_set.rs:419-458` — `Cursor` fields: `page` `:421`,
  `next_row` `:423`, `exhausted` `:425`, `limit` `:427`, `delivered` `:430`,
  `read_state` `:432`, `first_row` `:435`, `last_result_row` `:438`,
  `current: Option<Arc<Row>>` `:441`, `current_number` `:445`, `position`
  `:447`, `previous_rowset_size` `:449`, `current_valid` `:452`,
  `deleted_rows` `:454`, `updated_rows` `:457`.
- `sdk/src/odbc/result_set.rs:473-488` — `RowsetStep`:
  `Row { row: Arc<Row>, number: usize, index: usize }` `:474-481`,
  `NeedPage { start_row: u64 }` `:485`, `Done` `:487`.
- `sdk/src/odbc/result_set.rs:687-706` — `take_positioned_row(
  &mut self, absolute_number: usize) -> Option<Arc<Row>>`:
  `:688-690` exhausted returns `None`; `:691-695` page branch sets
  `next_row = index + 1` and does `Arc::new(row.clone())` (M12's single
  clone); `:696-697` current-row branch `Arc::clone(self.current.as_ref()?)`;
  `:698-699` otherwise `None`; `:701-704` stores the shared row in `current`,
  sets `current_number`, `current_valid = !deleted_rows*`, and
  `reset_read_position()`.
- `sdk/src/odbc/result_set.rs:535-545` — `install_rowset_current` wraps in
  `Arc::new`; `install_rowset_current_shared` takes `Arc<Row>` and resets
  `read_state`; `:549-551` `current_is_valid`; `:562-572` `mark_row_deleted`;
  `:576-585` `row_at` (page first, then current); `:591-598`
  `replace_rowset_row`; `:603-612` `merge_rowset_row_in_place`; `:623-626`
  `mark_row_deleted_in_place`; `:629-650` updated/deleted mark accessors.
- `sdk/src/odbc/result_set.rs:876-903` — `static_rowset_buffered` `:876-889`,
  `row_in_buffered_page` `:893-897`, `contains_row` `:901-903`.
- `sdk/src/odbc/result_set.rs:918-955` — `next_rowset`: forward-only branch
  `:925-939` (`advance`, `current.take()`, `NeedPage { start_row: 0 }`);
  static branch `:940-953` checks `contains_row(absolute)` for
  `absolute = start.saturating_add(filled)` and calls
  `take_positioned_row(absolute)` `:945`, returning
  `RowsetStep::Row { row, number: absolute, index: filled }` `:946-950` or
  `Done`. Every static rowset row therefore pays the page-row `Arc<Row>`
  clone and overwrites `current`.
- `sdk/src/odbc/result_set.rs:960-983` — `needs_page` static branch `:971-979`
  and forward-only branch `:981`; `:1156-1189` `ResultSet::from_page`.
- `sdk/src/odbc/ffi/statement/fetch.rs:136-156` — `write_row` takes
  `&ResultSet` and `&Row` and calls `result_set.write_bound_row` (does not
  read cursor state). `:1626-1681` — `write_forward_rows`; It destructures
  `RowsetStep::Row { row, number, index }` at `:1640` and calls `next_rowset`
  at `:1636-1638`. `:2305-2323` — `fetch_static_scroll` installs the rowset's
  first row via `install_rowset_current_shared(first, start)` `:2317-2319`.
  `:2363-2432` — `serve_static_buffered_rows`: calls `next_rowset` `:2375-2379`,
  destructures `RowsetStep::Row { row, number, index }` `:2380`, calls
  `write_row` with `&row` `:2391-2399`, records `state.first_row = Some(row)`
  only when `first_row` is `None` (`:2404-2406`, i.e. the rowset's first row),
  reads/clears marks via `row_is_deleted`/`row_is_updated` `:2381-2382` and
  `clear_row_updated(number)` `:2417`, installs a failing row's shared row at
  `:2422`, and stops on `NeedPage`/`Done` `:2428`.
- `sdk/src/odbc/handles/statement.rs:2429-2441` — `position_cursor_row` calls
  `take_positioned_row(absolute).is_some()` `:2435`.
- `sdk/src/odbc/convert/alloc_counter.rs:36-46` — test-only
  `#[global_allocator]` (`:36-37`) and
  `pub(crate) fn count_allocations<T>(render: impl FnOnce() -> T) -> (T, usize)`
  (`:41-46`). Existing uses in `result_set.rs`: import at `:2945`, M12
  allocation test at `:5311-5326`.
- Existing in-crate tests: helpers `text_row` `:4768-4778` and
  `static_text_result` `:4780-4798`; static buffering/needs-page tests
  `:4912-5070`; positioned-row tests `:5205-5505`; static rowset test
  `a_static_rowset_does_not_retain_rows_from_earlier_pages` `:5228-5308`
  (matches `RowsetStep::Row { number, .. }` at `:5241`, `:5245`, `:5253`,
  `:5257`); M12 allocation and behavior tests `:5311-5505`.
- `test-harness/tests/positioned_row_clone.rs:77-89` — M12 fixture helper
  `expect_rowstep_row` destructures `RowsetStep::Row { row, number, index }`
  and calls `assert_row(&row, expected)` through `AsRow` (implemented for
  `Row` and `Arc<Row>` only).
- `docs/audits/performance/agreed-findings.md:1314-1344` — P21 section, no status
  line; summary table P21 row `:228`; Grok-only row `:2041`.
  `docs/tracking/items/2026-12/P21.md:1-47` — `state: open`,
  `status_text: open`, `updated: 2026-12-27`.

## Target contract

- Static `next_rowset` for a rowset over the buffered page returns
  `RowsetStep::Row` for every row. The rowset's first row (`filled == 0`) is
  an owned shared row (`RowSource::Owned`, one deep clone plus the `Arc` = 3
  allocations) and becomes `current`; every later row (`filled > 0`) is
  `RowSource::Buffered(page_index)` (0 allocations), read in place from the
  buffered page by index without cloning and without changing `current`. The
  current-row fallback (`absolute == current_number` outside the page)
  returns `RowSource::Owned(Arc::clone(current))` (0 allocations).
  `RowsetStep::Row` keeps its variant name and `number`/`index` fields; its row
  payload is `RowSource`. The page stays `Vec<Row>`; `take_positioned_row`
  keeps its M12 single-clone behavior and `Option<Arc<Row>>` signature.
- Allocation bound: on a static `ResultSet` whose page has four rows each
  holding one `Text` cell, the four static `next_rowset(Static, 1, 0..4)`
  calls together allocate at most 3 times (current tree: 12 = 4 rows x 3, the
  cells `Vec`, the `Text` `String`, and the `Arc`), and each call for rows
  after the first allocates 0 times.
- After a static rowset, `current_row()` is the rowset's first row (by
  absolute `start`), `row_number()` is that row's absolute number, and
  `current_is_valid()` is `!deleted_rows.contains(&start)`; a second rowset
  starting at a later absolute row leaves that row current.
- Static `next_rowset` still returns `RowsetStep::Row` with
  `number = start + filled` and `index = filled` for each buffered page row in
  the snapshot, and `RowsetStep::Done` for a row past the snapshot, a row in
  the snapshot but not in the buffered page (unless it is the current row for
  the current-row fallback), or an exhausted cursor.
- The buffered page rows are neither consumed nor mutated: `row_at` and
  `take_positioned_row` still return the original row data after any number of
  static `next_rowset` calls, and repeated/earlier/later positioning works.
- `take_positioned_row` keeps its M12 single-clone behavior and
  `Option<Arc<Row>>` signature; page, current-row fallback, deleted-row
  validity, exhausted `None`, and read-state reset behaviors are unchanged.
- Deleted and updated marks (`mark_row_deleted`, `mark_row_updated`,
  `clear_row_updated`, `row_is_deleted`, `row_is_updated`) are unchanged by
  static `next_rowset`; a deleted row positioned afterwards is returned as
  before with `current_is_valid() == false`.
- Page replacement and the current-row fallback are unchanged: after
  `load_page_at` replaces the page, a current row outside the new page is
  still returned by `take_positioned_row` and `row_at`, a row that is neither
  in the page nor current returns `None` without changing the current state,
  and a page row positions normally.
- `advance`, forward-only `next_rowset` (including `NeedPage { start_row: 0 }`
  on a `has_more` page), `needs_page`, and `static_rowset_buffered` keep their
  current results.
- FFI behavior preserved: `serve_static_buffered_rows` still writes every row
  via `write_row`, records `state.first_row` only for the rowset's first row,
  and clears an updated mark after consuming the row; `fetch_static_scroll`
  still installs the rowset's first row as current; a failing row still
  installs that row as current and marks it invalid. `position_cursor_row` is
  unchanged.
- No public C ABI, wire, proto, diagnostic, SQLSTATE, or dependency change.

## Required coder unit tests

`Cursor` fields are private to `sdk/src/odbc/result_set.rs` (and
`Cursor::page` rows are private), so the `test-harness` crate cannot observe
clone counts or which rows were cloned. The **red assertion** is therefore an
in-crate unit test in `sdk/src/odbc/result_set.rs` added in the implementation
commit; the `test-harness` fixture is a green behavior-preservation guard. The
in-crate test module can reach
`crate::odbc::convert::alloc_counter::count_allocations` (test-only module,
compiled for the sdk lib test build). Use the existing `text_row` and
`static_text_result` helpers (`result_set.rs:4768-4798`).

- **Red allocation assertion —
  `static_rowset_clones_only_the_first_row` (in
  `sdk/src/odbc/result_set.rs`):** build a static `ResultSet`
  (`ResultSet::from_page(..., CursorType::Static)`) with a page of 4 rows
  (`first_row = 1`, `row_count = 4`, `has_more = false`), each one `text_row`
  (one `Cell` with `value::Kind::Text`). Run the four static steps inside one
  `count_allocations` closure **without** an intermediate `Vec`/`collect`
  (for example return a 4-tuple of `next_rowset(CursorType::Static, 1, 0..=3)`
  results):
  `let (steps, allocations) = count_allocations(|| (...));`
  Assert `allocations <= 3` (current tree: 12 = 4 rows x 3 allocations; first
  row clone 2 + `Arc` 1 = 3 after the fix). Assert each step matches
  `RowsetStep::Row { number, index, .. }` with numbers `1..=4` and indexes
  `0..=3`. Assert `row_at(1..=4)` still equals the original page rows and
  `take_positioned_row(1..=4)` still returns them. Assert after the rowset
  `current_row() == Some(&row1)`, `row_number() == 1`, and
  `current_is_valid()`. Fails on the current tree (`12 > 3`); green after the
  fix.
- **Green behavior-preservation unit tests (in
  `sdk/src/odbc/result_set.rs`, same test module):**
  - `static_rowset_rows_after_the_first_allocate_nothing`: fresh static page
    of 4 `text_row` rows (`row_count = 4`, `has_more = false`); call
    `next_rowset(CursorType::Static, 1, 0)` (the first row may allocate within
    the 3 bound); then for each `filled` in `1..=3`, call
    `let (step, allocations) = count_allocations(|| result_set.cursor.next_rowset(CursorType::Static, 1, filled));`
    and assert `allocations == 0` and the step's `(number, index)` is
    `(filled + 1, filled)`. On the current tree each call allocates 3; green
    after the fix.
  - `static_rowset_leaves_the_first_row_current`: static page rows 1..=4
    (`row_count = 4`, `has_more = false`); pre-position row 3 with
    `take_positioned_row(3)`; call `next_rowset(Static, 1, 0..=2)`; assert
    `current_row() == Some(&row1)`, `row_number() == 1`,
    `current_is_valid()`, and `row_at(1..=4)` unchanged. Then call
    `next_rowset(Static, 2, 0)` and `(Static, 2, 1)`; assert
    `current_row() == Some(&row2)`, `row_number() == 2`, and the page rows
    are still unchanged.
  - `static_rowset_keeps_deleted_and_updated_marks`: static page rows 1..=4;
    `mark_row_deleted(2)`, `mark_row_updated(3)`, `mark_row_updated(2)`
    (deleted stays un-updated); run `next_rowset(Static, 1, 0..=3)`; assert
    marks unchanged (`row_is_deleted(2)`, `!row_is_deleted(3)`,
    `row_is_updated(3)`, `!row_is_updated(2)`), `row_at(1..=4)` unchanged,
    `take_positioned_row(2)` returns row 2 with `current_is_valid() == false`,
    and `take_positioned_row(3)` returns row 3 with
    `current_is_valid() == true` and `row_is_updated(3)`; `clear_row_updated(3)`
    clears it.
  - `static_rowset_still_answers_the_current_row_outside_the_page`: static
    page rows 1..=2 (`row_count = 4`, `has_more = true`);
    `load_page_at` page rows 3..=4 (`first_row = 3`, `row_count = 4`,
    `has_more = false`, requested start 3); `install_rowset_current(row2, 2)`.
    `next_rowset(Static, 2, 0)` returns a row step `(number 2, index 0)` from
    the current-row fallback and leaves row 2 current and valid;
    `next_rowset(Static, 1, 0)` returns `Done` (not in page, not current);
    `next_rowset(Static, 3, 0)` returns a row step `(3, 0)`; `row_at` still
    answers rows 2, 3, and 4.
  - `an_exhausted_static_cursor_returns_done_from_next_rowset`: static page
    rows 1..=2 (`row_count = 2`, `has_more = false`); `advance` to
    `CursorStep::NoData`; `next_rowset(Static, 1, 0)` and `(Static, 2, 0)`
    return `RowsetStep::Done`; `take_positioned_row(1)` returns `None` with
    `current_row() == None`, `current_is_valid() == false`, and
    `row_number() == 2`.
  - **Existing tests:** update only the `RowsetStep::Row` row-field
    destructuring required by the new payload type. The in-crate test matches
    at `:5241`, `:5245`, `:5253`, `:5257` use `..` and stay unchanged and green
    with the `RowsetStep::Row` variant name kept; the FFI matches at
    `fetch.rs:1640` and `:2380` resolve the `RowSource`. No observable
    assertion changes. The M12 tests at `:5311-5505` stay green unchanged.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test static_rowset_clone -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/static_rowset_clone.rs` is the executable form of the
behavior-preservation half of this spec. It cannot observe the clone count or
`Cursor` fields, so it does not replace the red in-crate unit test above. It
constructs static `ResultSet`s with
`flex_odbc::odbc::result_set::{ResultSet, CursorType, RowsetStep, CursorStep}`
and `flex_odbc_proto::{Page, Row, Cell, Value, Result}`, and calls only public
cursor/result-set methods: `from_page`, `new`, `next_rowset`, `take_positioned_row`,
`row_at`, `current_row`, `row_number`, `current_is_valid`,
`replace_rowset_row`, `mark_row_deleted`, `mark_row_updated`,
`clear_row_updated`, `row_is_deleted`, `row_is_updated`, `load_page_at`,
`install_rowset_current`, `advance`, `needs_page`, and
`static_rowset_buffered`. To stay shape-agnostic it matches
`RowsetStep::Row { number, index, .. }` without naming or binding the row
payload field (now the pinned `RowSource` enum), matches
`RowsetStep::Done` / `NeedPage` with `matches!` (no `PartialEq`/`Debug`
requirement on the payload), and compares `take_positioned_row`'s result
through an `AsRow` helper implemented for `Row` and `Arc<Row>`. It does not
assert `current_row()` after `next_rowset`, because the current row after a
direct static `next_rowset` call changes from the last row to the rowset's
first row. It adds no dependency, needs no mock sidecar or FFI, and has no
unbounded wait.

| Test | Assertion |
| --- | --- |
| `static_rowset_steps_follow_absolute_rows_and_page_rows_stay_intact` | Static page rows 1..=3 (`row_count = 4`, `has_more = true`); `next_rowset(Static, 1, 0..=2)` returns `(number, index)` `(1,0)`, `(2,1)`, `(3,2)`; `filled = 3` (row 4 in snapshot, not buffered) and `4` (row 5 past snapshot) return `Done`; `row_at(1..=3)` equals the page rows and `row_at(4)` is `None`; a second rowset at `start = 2` returns `(2,0)`, `(3,1)` then `Done` for filled 2 and 3; `take_positioned_row(1..=3)` returns each page row with matching `current_row()`, `row_number()`, valid current; `row_at` still matches |
| `positioning_a_page_row_updates_current_row_and_row_number` | Static page rows 1..=3; `take_positioned_row(2)` returns row 2, `current_row()` row 2, `row_number()` 2, valid; repeated row 2, row 3, and earlier row 1 each return the page row with matching `current_row()` and `row_number()`; `row_at(1..=3)` equals the page rows |
| `static_rowset_preserves_deleted_and_updated_marks` | Static page rows 1..=4 (`row_count = 4`); `mark_row_deleted(2)`, `mark_row_updated(3)`, `mark_row_updated(2)`; `next_rowset(Static, 1, 0..=3)` returns `(1..=4, 0..=3)`; marks stay (`row_is_deleted(2)`, `!row_is_deleted(3)`, `row_is_updated(3)`, `!row_is_updated(2)`); `row_at(1..=4)` unchanged; `take_positioned_row(2)` returns row 2 with `current_is_valid() == false`; `take_positioned_row(3)` returns row 3 with `current_is_valid() == true` and `row_is_updated(3)`; `clear_row_updated(3)` clears the mark |
| `replacing_a_row_and_reloading_a_page_keep_the_current_row` | Static page rows 1..=2 (`row_count = 4`, `has_more = true`); `replace_rowset_row(updated1, 1)` updates `row_at(1)` and `current_row()`, and `take_positioned_row(1)` returns `updated1`; `load_page_at` page rows 3..=4 (`first_row = 3`, `row_count = 4`, `has_more = false`, requested 3); row 1 is still returned by `take_positioned_row(1)`/`row_at(1)` with `row_number()` 1 and valid current while `row_at(3..=4)` match the new page; row 2 returns `None` with row number/current row/valid unchanged; `take_positioned_row(3)` positions page row 3; row 1 then returns `None` with state unchanged |
| `forward_only_advance_and_rowset_steps_are_unchanged` | Forward-only page rows 1..=2 (`has_more = false`): `advance` returns `Row`, `Row` with matching `current_row()`/`row_number()`, then `NoData` with no current row and invalid current; a fresh result set's `next_rowset(ForwardOnly, 1, 0..=1)` returns `(1,0)`, `(2,1)` and filled 2 returns `Done`; a one-row `has_more` page gives `advance` `Row` then `More`, and `next_rowset(ForwardOnly, 1, 0)` `(1,0)` then filled 1 `NeedPage { start_row: 0 }` |
| `static_rowset_buffering_and_needs_page_are_unchanged` | Static page rows 1..=2 (`row_count = 4`, `has_more = true`): `static_rowset_buffered(1,2)`, `(2,1)`, `(5,1)`, `(3,0)` true; `static_rowset_buffered(2,2)` false; `needs_page(Static, 1, 0, 2)`, `(1, 1, 2)`, `(1, 2, 2)`, `(5, 0, 1)`, `(3, 0, 0)` are `None`; `needs_page(Static, 2, 0, 2)` and `(1, 1, 3)` are `Some(2)`; after `load_page_at` rows 3..=4 (`first_row = 3`, `row_count = 4`, `has_more = false`, requested 3): `static_rowset_buffered(3,5)` and `(3,2)` true, `(1,1)` false, `needs_page(Static, 3, 0, 5)` and `(3, 0, 2)` `None`, `needs_page(Static, 1, 0, 1)` `Some(1)` |
| `an_exhausted_static_cursor_has_no_rowset_step` | Static page rows 1..=2 (`row_count = 2`, `has_more = false`); `advance` to `NoData`; `next_rowset(Static, 1, 0)`, `(2, 0)`, and `(3, 0)` return `Done`; `take_positioned_row(1)`/`(2)` return `None`; `row_number()` stays 2, `current_row()` is `None`, `current_is_valid()` false |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  baseline JSON, no deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing result-set and cursor unit
  tests, the in-crate tests required above, the harness fixture, and the full
  suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `static_rowset_clones_only_the_first_row` (in-crate unit test) | host-only tooling | red on the current tree: 12 allocations > 3 (4 rows x 3) | **green** (<= 3) |
| `static_rowset_rows_after_the_first_allocate_nothing` (in-crate unit test) | host-only tooling | red on the current tree: 3 allocations per later row | **green** (0 per later row) |
| `static_rowset_leaves_the_first_row_current` (in-crate unit test) | host-only tooling | red on the current tree: current row is the last rowset row | **green** |
| `static_rowset_keeps_deleted_and_updated_marks` (in-crate unit test) | host-only tooling | green after implementation; behavior-preservation guard | **green** |
| `static_rowset_still_answers_the_current_row_outside_the_page` (in-crate unit test) | host-only tooling | green after implementation; behavior-preservation guard | **green** |
| `an_exhausted_static_cursor_returns_done_from_next_rowset` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `static_rowset_steps_follow_absolute_rows_and_page_rows_stay_intact` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `positioning_a_page_row_updates_current_row_and_row_number` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `static_rowset_preserves_deleted_and_updated_marks` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `replacing_a_row_and_reloading_a_page_keep_the_current_row` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `forward_only_advance_and_rowset_steps_are_unchanged` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `static_rowset_buffering_and_needs_page_are_unchanged` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `an_exhausted_static_cursor_has_no_rowset_step` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- **M12 fixture update (resolved in this fixture commit).** The M12 fixture
  `test-harness/tests/positioned_row_clone.rs:77-89` previously destructured
  `RowsetStep::Row { row, number, index }` and required `row` to be `Row` or
  `Arc<Row>`. The pinned `RowSource` payload breaks that shape, so this fixture
  commit updates `test-harness/tests/positioned_row_clone.rs` to match
  `RowsetStep::Row { number, index, .. }` and verify page rows through
  `result_set.cursor.row_at(number)` (unchanged `Option<Row>`), keeping only
  the `current_row()` assertions that hold both before and after the coder's
  change (after `filled == 0`: row 1; after `install_rowset_current(row4, 4)`
  and `filled == 3`: row 4; no `current_row()` assertion after `filled` 1 or
  2). The M12 fixture compiles and passes both before and after the coder's
  change.
- The index/source-enum design is pinned: `RowSource` as in Scope,
  `RowsetStep::Row` keeps its variant name and `number`/`index` fields, the
  page stays `Vec<Row>`, and `take_positioned_row`'s `Option<Arc<Row>>`
  signature and `position_cursor_row` are unchanged. Only the static branch of
  `next_rowset` and the FFI `RowSource` resolution are implementation work.
  The coder must keep the red allocation bound, the returned
  rows/numbers/indexes, the first-row current rule, and all observable cursor
  behavior listed in Scope.
- No ODBC reference conflict, no capture dependency, no `docs/archive/deferred/open.md`
  entry, and no delivery-tracking change beyond the P21 status and tracking
  item closure described in Scope.
