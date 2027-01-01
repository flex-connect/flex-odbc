# Positioned row double clone removal (Phase 0, tooling)

Plan task: `refactor-m12-positioned-row-clone`. Finding: accepted memory
finding M12 (low) in `docs/audits/memory/agreed-findings.md` (section "### M12", lines
496-516; the `M12` row at line 88 and the Grok reconciliation row at line
1369).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC behavior, SQLSTATE, diagnostic, or wire-protocol change.
There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, no
`docs/archive/deferred/open.md` change, and no `.claude/` write. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`, or
scripts changes. The tester changes only this spec and
`test-harness/tests/positioned_row_clone.rs`; the coder implements the
single-clone positioning in `sdk/src/odbc/result_set.rs` (and any in-crate
caller signature adaptation it requires), adds the required in-crate unit
tests there, and updates the M12 status lines in
`docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Clone the positioned row at most once.** `Cursor::take_positioned_row`
   currently clones the page row at `sdk/src/odbc/result_set.rs:679` and then
   clones it again into `self.current` at `:685`; the
   `else if self.current_number == absolute_number` branch at `:680-681` also
   clones `self.current` and then re-clones it into `self.current` at `:685`.
   Clone the row at most once and share the row between the returned value and
   `self.current` (for example via `Arc<Row>`), or otherwise avoid the second
   clone (for example by borrowing/indexing the page row as the current row).
2. **Same observable cursor behavior.** The returned row still equals the page
   row (or, outside the page, the current row), `current_row()` still reports
   the same row, `current_number` / `row_number()` is still the requested
   absolute number, `current_valid` / `current_is_valid()` is still
   `!deleted_rows.contains(&absolute_number)`, `next_row` is still updated to
   `index + 1` for a page row, `read_state` is still reset, a missing page and
   non-current row still returns `None` without changing the current state, and
   an exhausted cursor still returns `None` before looking at the page.
   `row_at`, `replace_rowset_row`, `install_rowset_current`,
   `mark_row_deleted`, `load_page_at`, `advance`, and `next_rowset` keep their
   current observable behavior, including retaining the current row across a
   page replacement and answering a row outside the buffered page through the
   current-row branch.
3. **Implementation surface.** `sdk/src/odbc/result_set.rs` for the fix and
   its unit tests, plus any in-crate signature adaptation the shared row type
   requires (for example `next_rowset` / `RowsetStep::Row` or the `.is_some()`
   call at `sdk/src/odbc/handles/statement.rs:2203`). No wire, proto, ODBC,
   SQLSTATE, diagnostic, or public C ABI change. The public Cursor read
   surface `current_row() -> Option<&Row>`, `row_number() -> usize`,
   `current_is_valid() -> bool`, `row_at(usize) -> Option<Row>`,
   `replace_rowset_row(Row, usize)`, `install_rowset_current(Row, usize)`,
   `mark_row_deleted(usize)`, and `load_page_at(Page, usize)` stays unchanged.
   If `take_positioned_row`'s Rust return type becomes a shared row handle
   (for example `Option<Arc<Row>>`), it must deref/compare to the same `Row`
   as `current_row()`; the Rust signature of `take_positioned_row` may change
   only for sharing, never its observable result.
4. **Update M12 memory status.** The `**Status:** open.` line in the M12
   section (`docs/audits/memory/agreed-findings.md:516`; `fixed (2026-12-28)` with
   code location, unit tests, and fixture, matching the M8/M6/M11 pattern) and
   the ``| M12 | Minor 2 — static cursor row cloned twice | low | open |`` row
   in the Grok reconciliation table (line 1369). No other edit to that file.
5. **No observable change.** Same rows, row numbers, validity, statuses,
   return codes, SQLSTATEs, diagnostics, `SQL_NO_DATA` behavior, rowset steps,
   and `SQLGetData` results.

Out of scope:

- No change to `SQLGetData` conversion, bound-column writing, rowset status
  writing, fetch-family tracking, `MAX_ROWS` handling, or cursor open/close
  semantics.
- No change to `row_at`, `replace_rowset_row`, `merge_rowset_row_in_place`,
  `install_rowset_current`, `mark_row_deleted`, `load_page_at`, `advance`,
  `next_rowset`, `needs_page`, or `absorb` behavior beyond what sharing the
  positioned row requires internally.
- No wire-protocol, sidecar, mock, sample, export-list, scenario, baseline,
  conformance, or dependency change; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (M12 is a memory finding, not a DEF
  entry); no `.claude/` writes.

## Base state (re-verified at branch base `2d5ebe30`)

- `sdk/src/odbc/result_set.rs:671-690` — `Cursor::take_positioned_row`:
  - `:671` signature `pub fn take_positioned_row(&mut self, absolute_number:
    usize) -> Option<Row>`;
  - `:672-674` `exhausted` returns `None`;
  - `:675-679` page lookup by `absolute_number.checked_sub(self.first_row)`
    sets `next_row = index + 1` and clones `row` (`row.clone()` — first
    clone);
  - `:680-681` `else if self.current_number == absolute_number` returns
    `self.current.clone()?` (first clone of the current-row branch);
  - `:682-683` otherwise returns `None`;
  - `:685` `self.current = Some(row.clone())` — second clone;
  - `:686-689` sets `current_number`, `current_valid = !deleted_rows*`,
    `reset_read_position()`, returns `Some(row)`.
- `sdk/src/odbc/result_set.rs:408-447` — `Cursor` fields: `page` `:410`,
  `next_row` `:412`, `exhausted` `:414`, `delivered` `:419`, `read_state`
  `:421`, `first_row` `:424`, `last_result_row` `:427`, `current: Option<Row>`
  `:430`, `current_number` `:434`, `current_valid` `:441`, `deleted_rows`
  `:443`.
- `sdk/src/odbc/result_set.rs:518-520` — `reset_read_position` clears
  `read_state`; `:524-529` `install_rowset_current`; `:533-535`
  `current_is_valid`; `:546-556` `mark_row_deleted` (positions on the deleted
  row through `row_at` + `install_rowset_current`); `:560-569` `row_at` (page
  first, then current); `:575-582` `replace_rowset_row`; `:587-596`
  `merge_rowset_row_in_place`; `:696-703` `finish`; `:715-741` `advance`;
  `:754-759` `load_page_at`; `:873-910` `next_rowset` (static branch calls
  `take_positioned_row` at `:900`).
- `sdk/src/odbc/handles/statement.rs:2203` — `position_cursor_row` consumes
  `take_positioned_row(absolute).is_some()`.
- `sdk/src/odbc/convert/alloc_counter.rs:1-46` — test-only allocator wrapper
  (`#[global_allocator] static GLOBAL: Counting`), `pub(crate) fn
  count_allocations<T>(render: impl FnOnce() -> T) -> (T, usize)` at `:41-46`;
  compiled only under `#[cfg(test)]` (`sdk/src/odbc/convert/mod.rs:9-10`).
  Existing uses: `convert/text.rs:527,566`, `convert/guid.rs:74`,
  `sidecar.rs:3098,3108`.
- Existing tests: `sdk/src/odbc/result_set.rs:4626-4729` cover static
  positioned rows, page replacement/current-row retention, `replace_rowset_row`,
  `mark_row_deleted`, and `next_rowset`; `:2946-3034` cover `finish`/M11 release.
  None counts allocations in `take_positioned_row`; the `current: Option<Row>`
  field is private to the module.
- M12 status is `open` at `docs/audits/memory/agreed-findings.md:516` and `:1369`.

## Target contract

- `take_positioned_row` performs at most one deep clone of the positioned row
  per call on the page-row path, so `count_allocations(||
  cursor.take_positioned_row(1))` on a static `ResultSet` whose page row holds
  one `Text` cell is at most 3 allocations (current tree: 4 — each `Row` clone
  allocates the cells `Vec` buffer and the `Text` `String`, two clones spell
  4; one clone plus an `Arc` allocation is 3; a borrow/index approach is 2).
- The returned row equals the page row for a page address; `current_row()`
  equals it; `row_number()` equals the absolute number; `current_is_valid()`
  reflects `deleted_rows`; `next_row` is `index + 1` for a page row; `read_state`
  is reset for both the page and the current-row branches.
- Repeated positioning on the same page row and on earlier/later page rows
  returns the same page row data each time; the page row is not consumed or
  mutated by positioning.
- The current-row branch (`absolute_number == current_number` outside the
  page) returns the current row and keeps it current; a row that is neither
  in the page nor the current row returns `None` without changing
  `current_number`, `current_row()`, or `current_valid`.
- An exhausted cursor returns `None` for every absolute row and keeps
  `current_row() == None` and `current_is_valid() == false`.
- `row_at`, `replace_rowset_row`, `install_rowset_current`, `mark_row_deleted`,
  `load_page_at`, `advance`, and static `next_rowset` return the same rows,
  numbers, indexes, and steps as today, including retaining the current row
  across a page replacement and answering a row outside the page from the
  current row.
- No public C ABI, wire, proto, diagnostic, SQLSTATE, or dependency change.

## Required coder unit tests

`Cursor` fields are private to the `sdk/src/odbc/result_set.rs` module, so
the `test-harness` crate cannot observe the clone count or `next_row` /
`read_state`. The **red assertion** is therefore an in-crate unit test in
`sdk/src/odbc/result_set.rs` added in the implementation commit; the
`test-harness` fixture is a green behavior-preservation guard. The in-crate
test module can reach `crate::odbc::convert::alloc_counter::count_allocations`
(test-only module, compiled for the sdk lib test build).

- **Red allocation assertion — `positioning_a_page_row_clones_the_row_at_most_once`
  (in `sdk/src/odbc/result_set.rs`):** build a static `ResultSet`
  (`ResultSet::from_page(..., CursorType::Static)`) whose page holds one row
  with one `Cell` whose `Value` is `value::Kind::Text(...)`; call
  `let (row, allocations) = count_allocations(|| result_set.cursor.take_positioned_row(1));`.
  Assert `allocations <= 3` (current tree: 4; one clone + `Arc`: 3; borrow/index:
  2), assert the returned row is `Some` and equals the page row, assert
  `result_set.cursor.current_row()` equals the page row, and assert
  `row_number() == 1`, `current_is_valid()`. The comparison must work whether
  the returned row is `Row` or a shared handle (`Arc<Row>`) dereferencing to
  `Row`. Fails on the current tree (`4 > 3`); green after the fix.
- **Green behavior-preservation unit tests (in `sdk/src/odbc/result_set.rs`,
  in the same test module):**
  - `positioning_a_page_row_is_repeatable_and_reports_it_current`: static page
    rows 1..=3; `take_positioned_row` of a middle row and the same row again
    returns equal page rows, makes it current, reports its absolute number and
    valid current; earlier and later page rows work and `next_row` advances as
    before.
  - `positioning_a_current_row_outside_the_page_returns_it`: after
    `load_page_at` installs a later page and `install_rowset_current` installs a
    row from an earlier page, `take_positioned_row` of that earlier row returns
    the current row and leaves the page; a row neither in the page nor current
    returns `None` and keeps the current state.
  - `positioning_a_deleted_row_is_invalid`: `mark_row_deleted(2)` then
    `take_positioned_row(2)` returns the page row with `current_valid == false`
    (`current_is_valid() == false`); a non-deleted row is valid; positioning the
    deleted row again stays invalid.
  - `positioning_an_exhausted_cursor_returns_none`: consume the page and reach
    `CursorStep::NoData` (`finish`), then `take_positioned_row` of the last
    delivered row and of another row both return `None` with no current row.
  - `positioning_a_page_row_updates_next_row`: take a page row and read
    `next_row` (or `advance` into the following page row) — `next_row` equals
    `index + 1` for the page row and the following `advance` consumes the next
    page row.
  - `positioning_a_row_resets_the_get_data_read_state`: set
    `read_state = Some(read_state())` (existing test helper), call
    `take_positioned_row` on a page row and on the current-row branch, and assert
    `read_state == None` after each.
- The existing `take_positioned_row`, `row_at`, `replace_rowset_row`,
  `mark_row_deleted`, `load_page_at`, `advance`, and `next_rowset` unit tests
  (`:4626-4729` and peers) stay green unchanged. If `take_positioned_row`'s
  return type or `RowsetStep::Row`'s row type becomes a shared handle, update
  those in-crate callers' deref/consumption without changing their assertions'
  observable behavior.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test positioned_row_clone -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/positioned_row_clone.rs` is the executable form of the
behavior-preservation half of this spec. It cannot observe the clone count,
`next_row`, or `read_state` (`Cursor` fields are private), so it does not
replace the red in-crate unit test above. It constructs static `ResultSet`s
directly from `flex_odbc::odbc::result_set::{ResultSet, CursorType}` and
`flex_odbc_proto::{Page, Row, Cell, Value}` and calls only public cursor
methods: `take_positioned_row`, `current_row`, `row_number`,
`current_is_valid`, `row_at`, `mark_row_deleted`, `load_page_at`,
`install_rowset_current`, `replace_rowset_row`, `advance`, and `next_rowset`.
A small `AsRow` helper compares either `Row` or `Arc<Row>` from
`take_positioned_row`/`RowsetStep::Row` against the expected proto row so the
fixture compiles both on the current tree and after a shared-handle signature
change. It adds no dependency, needs no mock sidecar or FFI, and has no
unbounded wait.

| Test | Assertion |
| --- | --- |
| `page_positioning_returns_and_keeps_the_page_row` | Static page rows 1..=3 (`row_count` 4, `has_more`); `take_positioned_row(2)` returns the page row, `current_row()` equals it, `row_number()` is 2, `current_is_valid()` is true; repeated row 2, row 3, and earlier row 1 return their page rows with matching `current_row()` and `row_number()`; `row_at(1)`/`row_at(3)` equal the page rows (green guard on the current tree) |
| `a_row_outside_the_page_is_positioned_from_the_current_row` | After `load_page_at` installs page rows 3..4 (`row_count` 4) and `install_rowset_current` installs row 2, `take_positioned_row(2)` returns row 2, `row_number()` 2, valid, with the page untouched; row 1 (neither in page nor current) returns `None` with row number and current row unchanged; page row 3 positions; row 2 after row 3 is now `None` (green guard) |
| `a_deleted_positioned_row_is_not_valid` | `mark_row_deleted(2)` makes the current row invalid; `take_positioned_row(2)` returns page row 2 with `current_is_valid() == false`; row 1 positions valid; row 2 positions invalid again; `row_at(2)` equals row 2 (green guard) |
| `an_exhausted_cursor_has_no_positioned_row` | Advance through rows 1 and 2 to `CursorStep::NoData`; `take_positioned_row(2)` and `(1)` return `None`; `row_number()` stays 2, `current_row()` is `None`, `current_is_valid()` is false (green guard) |
| `replacing_a_row_and_reloading_a_page_preserve_the_current_row` | `replace_rowset_row(updated, 1)` updates `row_at(1)` and `current_row()`; positioning row 1 returns the updated row; `load_page_at` page 2 keeps the old row 1 addressable through the current-row branch (`take_positioned_row(1)` and `row_at(1)`); page row 2 positions (green guard) |
| `static_rowset_steps_return_the_positioned_rows` | `next_rowset(CursorType::Static, 1, 0..=2)` returns `RowsetStep::Row` with numbers 1..=3, indexes 0..=2, and page rows 1..=3; `filled = 3` and `4` return `RowsetStep::Done`; after `install_rowset_current(row4, 4)`, `filled = 3` returns row 4 from the current-row branch (green guard) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  baseline JSON, no deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing result-set and cursor unit
  tests, the in-crate tests required above, and the full suite in the
  acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `positioning_a_page_row_clones_the_row_at_most_once` (in-crate unit test, added in the implementation commit) | host-only tooling | red on the current tree: 4 allocations > 3 (two `Row` clones) | **green** |
| `positioning_a_page_row_is_repeatable_and_reports_it_current` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `positioning_a_current_row_outside_the_page_returns_it` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `positioning_a_deleted_row_is_invalid` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `positioning_an_exhausted_cursor_returns_none` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `positioning_a_page_row_updates_next_row` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `positioning_a_row_resets_the_get_data_read_state` (in-crate unit test) | host-only tooling | green; behavior-preservation guard | **green** |
| `page_positioning_returns_and_keeps_the_page_row` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `a_row_outside_the_page_is_positioned_from_the_current_row` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `a_deleted_positioned_row_is_not_valid` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `an_exhausted_cursor_has_no_positioned_row` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `replacing_a_row_and_reloading_a_page_preserve_the_current_row` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `static_rowset_steps_return_the_positioned_rows` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- None. The M12 fix is a single behavior-preserving positioning change with no
  reference conflict and no capture dependency.
- `take_positioned_row`'s Rust return type and `RowsetStep::Row`'s row type are
  not pinned beyond sharing the row without a second clone; only the allocation
  bound (at most 3 on the page-row path), the returned row's equality with the
  page/current row, and the observable cursor behavior are pinned. The public C
  ABI and the Cursor read signatures listed in Scope stay unchanged.
- The coder updates the M12 status line (`docs/audits/memory/agreed-findings.md:516`)
  and the Grok reconciliation table row (`:1369`) in the implementation commit,
  and adds the in-crate tests; the tester edits neither `sdk/` nor the memory
  file. No `docs/archive/deferred/open.md` entry and no delivery-tracking change.
