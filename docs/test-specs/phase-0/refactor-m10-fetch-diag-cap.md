# Fetch diagnostic cap (Phase 0, tooling)

Plan task: `refactor-m10-fetch-diag-cap`. Finding: accepted memory finding
M10 (medium) in `docs/audits/memory/agreed-findings.md` (section "### M10", lines
424-455; summary row line 86; Grok-only findings row line 1391), tracked in
`docs/tracking/items/2026-12/M10.md`.

This is a **tooling** fixture, not an ODBC function capture. The ODBC reference
is silent on the maximum number of diagnostic records a fetch may retain: the
per-fetch diagnostic retention cap is **driver-defined**, so there is no
reference URL and no Reference digest. The change has no ODBC behavior,
SQLSTATE, diagnostic text, or wire-protocol change. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` work, no `docs/archive/deferred/open.md` change, and no
`.claude/` write. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, or scripts changes.

The tester changes only this spec, `test-harness/tests/fetch_diag_cap.rs`, and
the stale spec references in `docs/test-specs/phase-9/sql-fetch-scroll.md` and
`docs/test-specs/phase-10/diagnostic-completeness.md`. The coder implements the
cap in `sdk/src/odbc/diag.rs`, updates the existing cap unit test and adds the
required in-crate unit tests there, and updates the M10 status lines in
`docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving mitigation for fetches whose cap formula is at or
below 1,024; bounded retention for larger rowsets):

1. **Fixed fetch record cap.** Lower `MAX_FETCH_RECORDS` in
   `sdk/src/odbc/diag.rs` from `crate::odbc::MAX_ROW_ARRAY_SIZE * 4` (262,140)
   to the fixed constant **`1_024`**, and update its doc comment. `MAX_RECORDS`
   stays `16`.
2. **Keep the cap formula.** `fetch_record_cap(rowset_size, bound_columns)`
   keeps `rowset_size * (2 * bound_columns + 2)` (saturating arithmetic)
   clamped to `MAX_RECORDS..=MAX_FETCH_RECORDS` (16..=1,024).
3. **Keep per-row status in the row status array.** The fetch path still writes
   `SQL_ROW_SUCCESS`/`SQL_ROW_ERROR`/`SQL_ROW_NOROW` per row element into the
   application's status array; statuses are not derived from, or replaced by,
   the retained diagnostic records.
4. **Keep the fetch cap call.** The shared fetch path in
   `sdk/src/odbc/ffi/statement/fetch.rs` keeps calling
   `stmt.diags().set_record_cap(crate::odbc::diag::fetch_record_cap(
   plan.rowset_size, bound_columns))` after the diagnostics clear, with
   `bound_columns = plan.bindings.len() + usize::from(plan.bookmark_binding.is_some())`.
   No wire change.
5. **Eviction rule unchanged.** When the sink is full at any cap, remove the
   **last (newest) class `01` warning in the current record order**, else remove
   the **first (oldest) record**; then insert at the row-number/rank position.
   Row-number ordering (`SQL_ROW_NUMBER_UNKNOWN` -2, then no-row, then positive
   rows ascending), within-row rank, the 16-record default, `clear()` resetting
   the cap to 16, and the 4 KiB message bound are unchanged.
6. **Retention window unchanged.** Diagnostics stay on the statement after the
   fetch returns until the next nondiagnostic statement call clears them
   (`clear_statement_diags` -> `DiagSink::clear`); diagnostic read entrypoints
   (`SQLGetDiagRec`/`SQLGetDiagField`) do not clear them. One fetch retains at
   most `fetch_record_cap(...)` records, now bounded to 1,024.
7. **Stale spec correction (tester, fixture commit).** Replace the
   `MAX_FETCH_RECORDS = 65_535 * 4 = 262_140` references in
   `docs/test-specs/phase-9/sql-fetch-scroll.md` and
   `docs/test-specs/phase-10/diagnostic-completeness.md` with the fixed cap
   `1_024`, and point the named unit test at
   `fetch_record_cap_clamps_to_16_and_1024`. The formula, minimum 16, eviction
   rule, and row-number ordering text stay unchanged. No captured expectation,
   baseline JSON, `test-data`, or `PENDING_REPLAY` entry changes.
8. **Implementation surface.** `sdk/src/odbc/diag.rs` for the constant and its
   unit tests, `sdk/src/odbc/mod.rs` to drop the now-unused
   `MAX_ROW_ARRAY_SIZE` re-export, plus the M10 status lines in
   `docs/audits/memory/agreed-findings.md`
   (`### M10` `**Status:** open.` at line 455 and the
   `| M10 | M4 — fetch diagnostic cap up to 262,140 records | medium | open |`
   row at line 1391). No public C ABI, wire, proto, or dependency change.

Out of scope:

- No change to `MAX_RECORDS = 16`, `DiagSink::set_record_cap` (still floors at
  16), `DiagSink::clear`, `insert_record` ordering/eviction, `sanitize_record`,
  `bound_diagnostic_message` (4 KiB), or `associate_row`.
- No change to fetch conversion, row-status writing, `01S01` grouping, return
  codes, SQLSTATEs, `SQLGetData`, `SQL_NO_DATA`, `SQL_ATTR_MAX_ROWS`, cursor
  open/close/positioning, bookmark handling, or fetch-family tracking.
- No change to fetch behavior for rowsets whose formula cap is at or below
  1,024 (for example rowset 20 with 1 bound column, cap 80: 3.x retains 20
  records, extended retains 40, mixed outcomes retain 11).
- No ScenarioDefinition, `REQUIRED_SCENARIOS`, baseline JSON, golden list, or
  `PENDING_REPLAY` change; no `docs/archive/deferred/open.md` entry (M10 is a memory
  finding, not a DEF entry).
- No change to `docs/archive/agent-changes/phase-10-part-6-diagnostics-rules.md`
  (historical change record) or to `docs/tracking/`.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`; no `.claude/`
  write.

## Base state (re-verified at branch base `e1c84703`)

- `sdk/src/odbc/diag.rs:17-18` — `pub const MAX_RECORDS: usize = 16`.
- `sdk/src/odbc/diag.rs:20-22` — `pub const MAX_FETCH_RECORDS: usize =
  crate::odbc::MAX_ROW_ARRAY_SIZE * 4`. `crate::odbc::MAX_ROW_ARRAY_SIZE` is
  re-exported at `sdk/src/odbc/mod.rs:34` from `sdk/src/odbc_types.rs:780`
  (`65_535`), so the current ceiling is 262,140.
- `sdk/src/odbc/diag.rs:24-30` — `fetch_record_cap(rowset_size,
  bound_columns)` computes `rowset_size.saturating_mul(
  bound_columns.saturating_mul(2).saturating_add(2)).clamp(MAX_RECORDS,
  MAX_FETCH_RECORDS)`.
- `sdk/src/odbc/diag.rs:541-557` — `DiagSink::clear` clears records, sets
  `last_return_code = SQL_SUCCESS`, and resets `cap = MAX_RECORDS`;
  `set_record_cap(cap)` stores `cap.max(MAX_RECORDS)`.
- `sdk/src/odbc/diag.rs:813-849` — `insert_record` sanitizes and bounds the
  message, evicts while `records.len() >= cap` (last warning via
  `rposition(state_is_warning)`, else `pop_front()`), then inserts by
  `record_key` (row-number group, row, state rank), stable within equal keys.
- `sdk/src/odbc/diag.rs:1277-1285` — unit test
  `fetch_record_cap_clamps_to_16_and_262140` asserts `MAX_FETCH_RECORDS ==
  262_140` and `(20,1)=80`, `(1,0)=16`, `(10,3)=80`, `(65_535,1)=262_140`,
  `(65_535,3)=262_140`.
- Existing eviction/cap unit tests: `:1118-1125` `sink_is_bounded`,
  `:1220-1242` `record_cap_is_configurable_and_clear_resets_it` (cap 40),
  `:1244-1275` `raised_cap_evicts_newest_warning_before_errors` (cap 32),
  `:1287-1301` `full_sink_evicts_the_newest_warning_before_errors`,
  `:1303-1314` `full_sink_of_warnings_keeps_the_latest_records`.
- `sdk/src/odbc/ffi/statement/fetch.rs:1888-1986` — `SQLFetch`,
  `SQLFetchScroll`, and `SQLExtendedFetch` all route through `fetch_rowset`;
  `fetch_rowset` calls `clear_statement_diags` at `:1995` and sets the cap at
  `:2151-2157` (`FetchPlan::new`, `bound_columns`, `set_record_cap(
  fetch_record_cap(plan.rowset_size, bound_columns))`).
- `sdk/src/odbc/ffi/statement/mod.rs:227-230` — `clear_statement_diags` calls
  `stmt.diags().clear()` and resets the diagnostic row count.
- Existing conformance tests with rowset 20:
  `test-harness/tests/statement_extended_fetch.rs:293`
  `extended_fetch_large_rowset_groups_retained`, `:335`
  `extended_fetch_second_rowset_restarts_row_numbers`, `:391`
  `fetch_scroll_large_rowset_retains_row_error_records`, `:451`
  `fetch_scroll_large_rowset_mixed_outcomes`.
- M10 status is `open` at `docs/audits/memory/agreed-findings.md:455` and `:1391`.

## Target contract

- `MAX_FETCH_RECORDS == 1_024`, a fixed constant independent of
  `MAX_ROW_ARRAY_SIZE`. `MAX_RECORDS == 16`.
- `fetch_record_cap` keeps the formula and clamps to `16..=1_024`:
  - `fetch_record_cap(20, 1) == 80`
  - `fetch_record_cap(1, 0) == 16`
  - `fetch_record_cap(10, 3) == 80`
  - `fetch_record_cap(65_535, 1) == 1_024` (formula 262,140, clamped)
  - `fetch_record_cap(65_535, 3) == 1_024` (formula 524,280, clamped)
  - `fetch_record_cap(100, 5) == 1_024` (formula 1,200, clamped)
- `set_record_cap(1024)` admits at most 1,024 records in one sink; a 1,025th
  insertion evicts by the unchanged rule (newest class `01` warning first,
  else oldest record) and still leaves 1,024 records. `clear()` resets the cap
  to 16.
- All three fetch entrypoints still call
  `set_record_cap(fetch_record_cap(...))` after their diagnostics clear; no
  request bytes change.
- Per-row status array is unchanged: rowset 20 with per-row `07006` errors
  writes 20 × `SQL_ROW_ERROR`; mixed outcomes write 9 × `SQL_ROW_SUCCESS` then
  11 × `SQL_ROW_ERROR`; an unfetched trailing element is `SQL_ROW_NOROW`.
- Fetches with formula cap at or below 1,024 keep every retained record today
  (rowset 20, 1 bound column, cap 80: 3.x `SQLFetchScroll` retains 20 `07006`
  records with row numbers 1..=20; `SQLExtendedFetch` retains 40 records
  `[07006@i, 01S01@i]` with row numbers 1,1..20,20; mixed outcomes retain 11
  `22003` records at row numbers 10..=20; all column numbers -1).
- Fetches whose formula cap exceeds 1,024 retain at most 1,024 records, with
  the existing eviction rule applied as each record is inserted.
- Diagnostics persist after the fetch returns until the next nondiagnostic
  statement call clears them; diagnostic reads do not clear them. `SQLRowCount`
  (and another fetch) clears the previous fetch's records and resets the cap to
  16.
- No public C ABI, wire, proto, SQLSTATE, diagnostic-message, or dependency
  change.

## Required coder unit tests

The `test-harness` crate cannot see `MAX_FETCH_RECORDS` or construct a sink
with a chosen cap through FFI, so the **red assertion** is an in-crate unit
test in `sdk/src/odbc/diag.rs` added/updated in the implementation commit; the
`test-harness` fixture below is a green behavior-preservation guard.

- **Red cap assertion — rename/update
  `fetch_record_cap_clamps_to_16_and_1024` (in `sdk/src/odbc/diag.rs`):**
  replace the existing `fetch_record_cap_clamps_to_16_and_262140` assertions
  with `assert_eq!(MAX_FETCH_RECORDS, 1_024)` and
  `assert_eq!(fetch_record_cap(20, 1), 80)`,
  `assert_eq!(fetch_record_cap(1, 0), 16)`,
  `assert_eq!(fetch_record_cap(10, 3), 80)`,
  `assert_eq!(fetch_record_cap(65_535, 1), 1_024)`,
  `assert_eq!(fetch_record_cap(65_535, 3), 1_024)`, and
  `assert_eq!(fetch_record_cap(100, 5), 1_024)`. Red on the base tree
  (`MAX_FETCH_RECORDS == 262_140`); green after the fix.
- **Red cap eviction assertion — add
  `fetch_cap_sink_retains_1024_and_evicts_by_rule` (in
  `sdk/src/odbc/diag.rs`):** create a `DiagSink`, `clear()` then
  `set_record_cap(MAX_FETCH_RECORDS)` (or a cap pinned to `1_024`); push more
  than 1,024 error records (for example 1,028 `HY000` errors) and assert
  `sink.len() == 1_024`, the oldest four were evicted (first message is the
  5th), and the last message is the newest. Then `clear()`,
  `set_record_cap(MAX_FETCH_RECORDS)`, push 1,023 `01004` warnings plus one
  `HY000` error, push one more `HY000` error, and assert `sink.len() == 1_024`,
  the newest warning (warning 1,023) was evicted, both errors are present and
  precede the remaining warnings, and warning 1 is still present. Push further
  errors until all warnings are gone and assert errors then evict oldest-first
  (FIFO). Fails if the cap is above 1,024 (1,028 records retained) or if the
  eviction rule changed.
- **Existing tests stay green unchanged:** `sink_is_bounded`,
  `record_cap_is_configurable_and_clear_resets_it`,
  `raised_cap_evicts_newest_warning_before_errors`,
  `full_sink_evicts_the_newest_warning_before_errors`,
  `full_sink_of_warnings_keeps_the_latest_records`, and the ordering tests
  (`insert_orders_by_row_number_then_rank`, `push_orders_class_02_...`).
  The conformance tests in `test-harness/tests/statement_extended_fetch.rs`
  listed in Base state stay green unchanged.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test fetch_diag_cap -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test statement_extended_fetch -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/fetch_diag_cap.rs` is the executable form of the
behavior-preservation half of this spec. It drives the mock sidecar through
the existing harness helpers (`SidecarConfig`, `alloc_env`, `alloc_connect`,
`exec_direct`, `SQLSetStmtAttr`, `SQLBindCol`, `SQLFetchScroll`,
`SQLExtendedFetch`, `SQLGetDiagField`, `SQLGetDiagRec`, `SQLRowCount`) with
`select n from many_rows` and a rowset of 20 (cap 80, below both the old and
new ceilings), so it is green on the base tree and after the fix. It does not
assert the 1,024 ceiling; that red assertion is the in-crate unit tests above.
All tests hold a process-global `Mutex` around the `SidecarConfig` env guard
and add no dependency; no unbounded wait.

| Test | Assertion |
| --- | --- |
| `fetch_scroll_rowset_retains_row_error_records_with_status_array` | `SQLFetchScroll(SQL_FETCH_NEXT)` rowset 20, `many_rows`, column 1 `SQL_C_TYPE_DATE` (`07006` per row): `SQL_ERROR`; rows fetched 20; status array 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 20; records `07006` for row numbers 1..=20 ascending; column numbers all -1 |
| `extended_fetch_rowset_groups_retain_status_array` | `SQLExtendedFetch` rowset 20, same binding: `SQL_SUCCESS_WITH_INFO`; row count 20; status array 20 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 40; records `[07006, 01S01]` per row for row numbers 1,1..20,20; column numbers all -1 |
| `fetch_scroll_mixed_outcomes_retains_only_failed_rows` | `SQLFetchScroll(SQL_FETCH_NEXT)` rowset 20, `many_rows`, column 1 `SQL_C_CHAR` BufferLength 2: `SQL_SUCCESS_WITH_INFO`; rows fetched 20; statuses 9 × `SQL_ROW_SUCCESS` then 11 × `SQL_ROW_ERROR`; `SQL_DIAG_NUMBER` 11; records `22003` for row numbers 10..=20; column numbers all -1 |
| `fetch_diagnostics_persist_after_return_until_next_statement_call` | `SQLFetchScroll` rowset 20 date-binding fetch returns `SQL_ERROR`; repeated `SQL_DIAG_NUMBER` reads and a `SQLGetDiagRec` loop over records 1..=20 still see 20 `07006` records (reads do not clear); a subsequent `SQLRowCount` call succeeds, then `SQL_DIAG_NUMBER` is 0 and `SQLGetDiagRec` record 1 is `SQL_NO_DATA` |

## Replay plan

- No `DriverApi` method, `SUPPORTED_CALLS`, `KNOWN_CALLS`, `REQUIRED_SCENARIOS`,
  golden list, `PENDING_REPLAY` table entry, or baseline JSON change.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling test (`replay: none`, `portability: host`). No SQL Server capture, no
  `ScenarioDefinition`, no baseline JSON, no deviation entry in
  `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing diagnostic, fetch, and
  conformance unit/ABI tests and the full suite in the acceptance commands,
  which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (base tree) | After implementation |
| --- | --- | --- | --- |
| `fetch_record_cap_clamps_to_16_and_1024` (in-crate unit test; replaces the 262,140 test) | host-only tooling | red on base tree: `MAX_FETCH_RECORDS == 262_140` | **green** |
| `fetch_cap_sink_retains_1024_and_evicts_by_rule` (in-crate unit test, added in implementation commit) | host-only tooling | red on base tree: sink retains 1,028 records at cap | **green** |
| `fetch_scroll_rowset_retains_row_error_records_with_status_array` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `extended_fetch_rowset_groups_retain_status_array` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `fetch_scroll_mixed_outcomes_retains_only_failed_rows` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |
| `fetch_diagnostics_persist_after_return_until_next_statement_call` | host-only tooling (`replay: none`, `portability: host`) | green; behavior-preservation guard | **green** |

## Conflicts / pending

- None. The ODBC reference is silent on a fetch diagnostic retention cap (the
  cap is driver-defined), so there is no reference conflict and no capture
  dependency.
- The tester updates the stale `262_140` references in
  `docs/test-specs/phase-9/sql-fetch-scroll.md` and
  `docs/test-specs/phase-10/diagnostic-completeness.md` in the fixture commit.
  `docs/archive/agent-changes/phase-10-part-6-diagnostics-rules.md:61,158` also names
  262140 as a historical agent-change record and is left untouched.
- The coder updates the M10 status lines (`docs/audits/memory/agreed-findings.md:455`
  and `:1391`) in the implementation commit and adds/updates the in-crate
  tests; the tester edits neither `sdk/`, `docs/audits/memory/agreed-findings.md`,
  `docs/tracking/`, nor `.claude/`. No `docs/archive/deferred/open.md` entry and no
  delivery-tracking change.
