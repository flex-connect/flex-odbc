# Forward-only page overlap release (Phase 0, tooling)

Plan task: `refactor-m11-page-overlap`. Finding: accepted memory finding M11
(low) in `docs/audits/memory/agreed-findings.md` (section "### M11", lines 457-484;
the `M11` row at line 87 and the Grok reconciliation row at line 1358).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC behavior, SQLSTATE, or wire-protocol change. There is no
SQL Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no
baseline JSON, no `PENDING_REPLAY` work, no `docs/archive/deferred/open.md` change, and
no `.claude/` write. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, or scripts changes. The tester
changes only this spec and `test-harness/tests/forward_page_release.rs`; the
coder implements the release in `sdk/src/odbc/result_set.rs` and
`sdk/src/odbc/ffi/statement/fetch.rs`, adds the required in-crate unit tests
there, and updates the M11 status lines in `docs/audits/memory/agreed-findings.md`
only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Release consumed forward-only page rows before the page request.** When
   `fetch_forward_only` needs a continuation page for a forward-only cursor,
   release the consumed rows of the fully consumed page before
   `request_forward_page` sends the `FetchRequest`: clear `page.rows` and shrink
   its capacity to 0. Keep the page's `has_more` and position metadata
   (`first_row`, `row_count`, `next_row`, `delivered`, `exhausted = false`),
   the current row (`current`, `current_number`, `current_valid`), and any
   partial `SQLGetData` read state. The consumed rows must not be retained
   across the sidecar round trip, so the old page's row buffer does not overlap
   the wire buffer and the new page.
2. **Forward-only page replacement stays ordered.** `absorb` /
   `install_page` still install the new page only after it is decoded, resetting
   `next_row = 0` and delivering the new rows in order with continuing row
   numbers. `advance` still returns `CursorStep::More` at the end of a consumed
   page while `has_more` is true, and `needs_page(ForwardOnly, 0, 0, 1)` still
   returns `Some(0)`. `forward_fetch_needs_page` behavior is unchanged.
3. **Failed page requests stay retryable.** A failed forward-only page request
   (for example a transport failure: `SQL_ERROR`/`08S01` with the sidecar shut
   down) installs no page and leaves the cursor ready to retry: `has_more`
   remains true, the cursor is not exhausted, and the current row, row number,
   and position metadata are unchanged. A retry still attempts the page request
   rather than reporting `SQL_NO_DATA`.
4. **Implementation surface.** `sdk/src/odbc/result_set.rs` (the `Cursor`
   release operation and its unit tests; the method name is not pinned),
   `sdk/src/odbc/ffi/statement/fetch.rs` (`fetch_forward_only` calls the release
   after `needs_page` returns `Some(start)` and before `request_forward_page`;
   plus the required behavior-preservation unit tests), and the M11 status in
   `docs/audits/memory/agreed-findings.md`: the `**Status:** open.` line in the M11
   section (line 484; `fixed (2026-12-28)` with code location, unit tests, and
   fixture, matching the M8/M6 pattern) and the
   ``| M11 | Minor 1 — old/new page overlap during fetch | low | open |`` row in
   the Grok reconciliation table (line 1358). No public API change is required;
   `Cursor` and its fields are module-private to `result_set.rs`.
5. **No observable change.** Same rows, row numbers, statuses, return codes,
   SQLSTATEs, diagnostics, `SQL_NO_DATA` behavior, `SQL_ATTR_MAX_ROWS` clamping,
   `SQLGetData` results, and wire requests (ordering, count, and content of
   `FetchRequest`).

Out of scope:

- **Static-cursor page replacement.** `install_static_page` / `load_page_at`
  and `request_static_page` are unchanged: a static cursor needs scroll-back
  rows, and dropping its old page before the request would change error
  behavior on a failed request (the old page must stay installed until the new
  page is validated and installed).
- No change to `finish`, `advance`, `needs_page`, `absorb`, `install_page`,
  `install_static_page`, or `forward_fetch_needs_page` semantics.
- No change to diagnostics, fetch-family tracking, rowset status writing,
  bound-column conversion, block-rowset positioning, or `SQLGetData`.
- No wire-protocol, sidecar, mock, sample, export-list, scenario, baseline, or
  conformance change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to `docs/archive/deferred/open.md` (M11 is a memory finding, not a DEF
  entry); no `.claude/` writes.

## Base state (re-verified at branch base `44cc1935`)

- `sdk/src/odbc/result_set.rs:408-447` — `Cursor` fields; `page: Page` is
  private to the module and `Page.rows` holds the buffered rows.
- `sdk/src/odbc/result_set.rs:696-703` — `finish` sets `exhausted`, clears
  `current`/`current_valid`/`read_state`, and does `page.rows.clear()` plus
  `page.rows.shrink_to_fit()`; this is the only row-buffer release site.
- `sdk/src/odbc/result_set.rs:706-731` — `advance` consumes a forward-only row
  with `std::mem::take(&mut self.page.rows[self.next_row])` (`:717`), keeps the
  page's consumed slot as an empty row, and returns `CursorStep::More` when the
  page is consumed and `page.has_more` is true.
- `sdk/src/odbc/result_set.rs:754-807` — `install_static_page` and
  `install_page` replace `self.page` only after the new page is available
  (validation/trimming); `install_page` resets `next_row = 0` and cursor state.
- `sdk/src/odbc/result_set.rs:832-842` — `forward_fetch_needs_page` uses the
  remaining `page.rows.len() - next_row`, `page.has_more`, and the row limit.
- `sdk/src/odbc/result_set.rs:905-940` — `needs_page` returns `Some(0)` for a
  forward-only page with `has_more && !exhausted` while `filled < rowset_size`;
  `absorb` dispatches to `load_page_at` (static) or `load_page` (forward-only).
- `sdk/src/odbc/ffi/statement/fetch.rs:1469-1606` — `fetch_forward_only` loops:
  `write_forward_rows` consumes rows, `needs_page` returns `Some(0)` for a
  forward-only page with `has_more`, `request_forward_page` (`:1709-1770`)
  sends the `FetchRequest` while the old page is still installed, then
  `absorb_forward_page` installs the new page.
- `sdk/src/odbc/result_set.rs` tests (`:2813` onward) already cover `finish`
  releasing rows and capacity (`:2946-2960`) and page-limit trimming; no test
  releases consumed forward-only rows before a page request, and
  `fetch_forward_only` has no in-crate test module.
- Existing mock-only forward-only boundary coverage:
  `test-harness/tests/statement_fetch.rs:126-246` and
  `test-harness/tests/fetch_call_cost.rs` use the mock's `fetch-batches` mode.
- M11 status is `open` at `docs/audits/memory/agreed-findings.md:484` and `:1358`.

## Target contract

- `Cursor` has a release operation for the consumed forward-only page rows
  (for example `release_consumed_page`; the name is not pinned) that clears
  `page.rows` and shrinks its capacity to 0 while keeping `page.has_more`, the
  page's position metadata, `next_row`, `delivered`, `exhausted = false`, the
  current row and row number, `current_valid`, `deleted_rows`, `read_state` /
  partial `SQLGetData` state, and the row limit. It does not clear the current
  row and does not mark the cursor exhausted.
- `fetch_forward_only` calls the release after `needs_page(ForwardOnly, ...)`
  returns `Some(start)` and before `request_forward_page` sends the
  `FetchRequest`. A `FetchRequest` is therefore sent while `page.rows` is empty
  with capacity 0 (no old row buffer held across the round trip).
- After consuming a page with `has_more` (`advance` returns `More`), `advance`
  still returns `CursorStep::More`, `needs_page(CursorType::ForwardOnly, 0, 0,
  1)` still returns `Some(0)`, and `row_number()` / `current_row()` still report
  the last delivered row.
- Installing the next page (`absorb` / `load_page` / `install_page` /
  `replace_page`) delivers its rows in order with continuing row numbers,
  resets the read position, and ends with `SQL_NO_DATA` at the true end and
  after `SQL_ATTR_MAX_ROWS`.
- A failed page request (transport failure `SQL_ERROR`/`08S01` with the sidecar
  shut down, or a sidecar operation failure mapped as before) installs no page,
  leaves `exhausted = false` and `has_more = true`, keeps the current row and
  row number, and the next fetch still requests a page (does not report
  `SQL_NO_DATA`).
- Static-cursor replacement (`install_static_page`, `load_page_at`,
  `request_static_page`) and all other fetch paths are unchanged.
- No public API, diagnostic, SQLSTATE, wire, or dependency change.

## Required coder unit tests

`Cursor.page` is private to the `sdk/src/odbc/result_set.rs` module, so the
`test-harness` crate cannot observe the released row buffer. The **red
assertion** is therefore an in-crate unit test in `sdk/src/odbc/result_set.rs`
added in the implementation commit; the `test-harness` fixture is a green
behavior-preservation guard.

- **Red release assertion — `releasing_consumed_forward_only_rows_keeps_page_state`
  (in `sdk/src/odbc/result_set.rs`):** build a `ResultSet` with a one-row page
  whose `has_more` is true (`Cursor::new` or `ResultSet::new`), `advance()` to
  consume the row (`CursorStep::Row`), then `advance()` again to reach
  `CursorStep::More`; record `row_number()` and the current row. Call the
  release method. Assert `page.rows.is_empty()` and `page.rows.capacity() == 0`,
  `page.has_more` is still true, the cursor is not exhausted, `advance()` still
  returns `CursorStep::More`, `needs_page(CursorType::ForwardOnly, 0, 0, 1)`
  still returns `Some(0)`, and the current row and row number are kept (the
  last delivered row, for example 1). Then install the next page
  (`absorb(page, CursorType::ForwardOnly, 0)` or `load_page`) and assert the
  new rows are delivered in order with continuing row numbers and then
  `CursorStep::NoData` when `has_more` is false. Fails before implementation
  (no release method / consumed buffer stays allocated); green after.
- **Green behavior-preservation unit test —
  `forward_only_fetch_across_pages_preserves_rows_and_limit` (in
  `sdk/src/odbc/ffi/statement/fetch.rs` or the existing `statement` test
  module):** drive a forward-only FFI fetch path across a page boundary
  (existing `install_result(..., CursorType::ForwardOnly)` with a page that has
  `has_more = true`, plus a test sidecar or existing statement test fixture that
  answers `FetchRequest` with the continuation page). Assert the delivered rows
  and row numbers (`SQL_ATTR_ROW_NUMBER`), `SQLGetData` on the current row
  after the boundary, `SQL_NO_DATA` at the end (and repeated fetches stay
  `SQL_NO_DATA`), and `SQL_ATTR_MAX_ROWS` across the page boundary (the limit
  trims the continuation page and stops at the limit). Green on the current
  tree; guards row, position, and limit behavior while the release is added.
- **Green failed-request unit test —
  `failed_forward_page_request_leaves_the_cursor_retryable` (in
  `sdk/src/odbc/ffi/statement/fetch.rs` or the existing `statement` test
  module):** with a forward-only cursor positioned on the last row of a page
  whose `has_more` is true, make the next page request fail on the transport
  (`SQL_ERROR`/`08S01`, sidecar shut down). Assert the cursor state is
  unchanged: the current row and row number are kept, `has_more` stays true,
  and the cursor is not exhausted; a retry still attempts the page request and
  returns `SQL_ERROR`/`08S01` (not `SQL_NO_DATA`). Sidecar shutdown can be
  asserted through the existing test sidecar's `session_is_dead()` (pattern:
  `sdk/src/odbc/ffi/statement/mod.rs:2944-2972`). Green on the current tree.
- The existing `finish` release tests (`:2946-2974`), `advance` / `needs_page`
  tests, and `a_failed_fetch_still_sets_the_fetch_family`
  (`statement/mod.rs:1610-1743`) stay green unchanged.
- The failed-request path has no fault-injection seam beyond existing test
  transports; no new seam is required.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test forward_page_release -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/forward_page_release.rs` is the executable form of the
behavior-preservation half of this spec. It cannot observe the released row
buffer (`Cursor.page` is private), so it does not replace the red in-crate unit
test above. It drives the linked SDK through FFI against the mock sidecar's
deterministic `fetch-batches` mode (`select customer_id from customers order by
customer_id`: one initial row and a pending five-row continuation) and asserts
the observable behavior is unchanged. Tests serialize their whole body with a
`static Mutex` because `SidecarConfig` mutates process-global
`MOCK_SIDECAR_*` variables; acceptance also runs `--test-threads=1`. No
dependency is added, no wait is unbounded, and no internal helper is pinned.

| Test | Assertion |
| --- | --- |
| `single_row_fetch_spans_the_page_boundary` | Bind column 1 as `SQL_C_SLONG`; six `SQLFetch` calls return `SQL_SUCCESS` with values/indicator `(1..=6, 4)` and `SQL_ATTR_ROW_NUMBER` 1..=6; exactly 1 `request fetch`; two final `SQLFetch` calls return `SQL_NO_DATA` with still 1 `request fetch` (green guard on the current tree) |
| `block_rowset_spans_the_page_boundary` | With `SQL_ATTR_ROW_ARRAY_SIZE = 3`, `SQL_ATTR_ROW_STATUS_PTR`, and `SQL_ATTR_ROWS_FETCHED_PTR` (initialized), fetches return `SQL_SUCCESS` with rows-fetched 3 and statuses `[SQL_ROW_SUCCESS; 3]`, then again 3 and `[SQL_ROW_SUCCESS; 3]` (1 `request fetch` total), then `SQL_NO_DATA` with rows-fetched 0 (green guard on the current tree) |
| `sql_get_data_after_page_boundary` | After two single-row fetches (row 2 comes from the continuation page, 1 `request fetch`), `SQL_ATTR_ROW_NUMBER` is 2 and `SQLGetData(column 1, SQL_C_CHAR, 64)` returns `SQL_SUCCESS`, `"2"`, indicator 1 (green guard on the current tree) |
| `max_rows_caps_the_rowset_across_the_page_boundary` | With `SQL_ATTR_MAX_ROWS = 5` and `SQL_ATTR_ROW_ARRAY_SIZE = 3`, fetches return `SQL_SUCCESS` with `(3, [SQL_ROW_SUCCESS; 3])`, then `(2, [SQL_ROW_SUCCESS, SQL_ROW_SUCCESS, SQL_ROW_NOROW])`, then `SQL_NO_DATA` with rows-fetched 0 (green guard on the current tree) |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  baseline JSON, no deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing fetch and cursor unit tests,
  the in-crate tests required above, and the full suite in the acceptance
  commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `releasing_consumed_forward_only_rows_keeps_page_state` (in-crate unit test) | host-only tooling | **red**: no release method; the consumed page keeps its row buffer across the page request | **green** |
| `forward_only_fetch_across_pages_preserves_rows_and_limit` (in-crate unit test) | host-only tooling | green; behavior-preservation guard for rows, row numbers, `SQLGetData`, `SQL_NO_DATA`, and `MAX_ROWS` across pages | **green** |
| `failed_forward_page_request_leaves_the_cursor_retryable` (in-crate unit test) | host-only tooling | green; behavior-preservation guard for `08S01`, sidecar shutdown, unchanged cursor state, and retryable page request | **green** |
| `single_row_fetch_spans_the_page_boundary` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `block_rowset_spans_the_page_boundary` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `sql_get_data_after_page_boundary` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `max_rows_caps_the_rowset_across_the_page_boundary` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- None. The M11 fix is a single behavior-preserving release before the
  forward-only page request; it has no reference conflict and no capture
  dependency.
- Static-cursor overlay is explicitly out of scope: the old static page must
  stay installed until the replacement page is validated and installed, so
  dropping it before the request would change failure behavior.
- The release method's name and the exact call site line are not pinned; only
  the behavior (empty row buffer with capacity 0 before the request, preserved
  page metadata/current row, unchanged observable fetch results) is pinned.
- The coder updates the M11 status line and the Grok reconciliation table row
  in `docs/audits/memory/agreed-findings.md` in the same PR. No
  `docs/archive/deferred/open.md` entry and no delivery-tracking change.
