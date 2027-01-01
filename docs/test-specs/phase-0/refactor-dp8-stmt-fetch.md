# Statement fetch domain out of FFI (Phase 0, tooling)

Plan task: `refactor-dp8-stmt-fetch` (DP8 fetch family). Finding: accepted design
finding DP8 (medium) in `docs/audits/design-patterns/agreed-findings.md` (`:293-322`;
Accepted summary row `:49`; Grok-only findings row `:631`), tracked in
`docs/tracking/items/2026-12/DP8.md`.

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
module-boundary refactor with no ODBC behavior, SQLSTATE, or wire-protocol
change. There is no SQL Server scenario, no `ScenarioDefinition`, no
`REQUIRED_SCENARIOS` change, no baseline JSON, no `PENDING_REPLAY` work, and no
`docs/archive/deferred/open.md` change. Nothing under `tools/sqlserver-baseline/`,
`test-data/expected/`, `proto/`, `samples/`, `scripts/`, or `.claude/` changes.
The tester changes only this spec and
`test-harness/tests/stmt_fetch_domain.rs`; the coder implements the refactor
and updates the DP8 status in `docs/audits/design-patterns/agreed-findings.md`; the
architect closes `docs/tracking/items/2026-12/DP8.md` and regenerates
`docs/tracking/items.csv`.

## Base state (re-verified at `origin/main` `21b58a97`)

- `sdk/src/odbc/ffi/statement/fetch.rs` is 3,494 lines (`exec.rs` 3,369,
  `mod.rs` 4,560, `bulk.rs` 1,803; the task brief's 3,355/3,244/4,272/1,725
  figures are stale). No `sdk/src/odbc/stmt/` module exists.
- `sdk/src/odbc/ffi/statement/fetch.rs` items in scope:
  `FetchContract` enum (`:17`), `FetchPlan` struct (`:45`), `StaticFetch` struct
  (`:2349`), `fetch_forward_only` (`:1475`), `write_forward_rows` (`:1626`),
  `absorb_forward_page` (`:1687`), `request_forward_page` (`:1725`),
  `request_static_page` (`:1789`), `write_fetch_outputs` (`:1855`),
  `fetch_no_data` (`:1887`), `fetch_rowset` (`:1996`), `fetch_static`
  (`:2197`), `serve_static_buffered_rows` (`:2366`), `fetch_static_remote`
  (`:2459`).
- FFI exports in the same file: `SQLSetPos` (`:1373`), `SQLFetch` (`:1898`),
  `SQLFetchScroll` (`:1923`), `SQLExtendedFetch` (`:1956`), plus `SQLGetData`,
  `SQLColAttribute`, `SQLColAttributeW`, `SQLDescribeCol`, `SQLDescribeColW`,
  `SQLNumResultCols`, and `SQLRowCount` (re-exported at
  `sdk/src/odbc/ffi/statement/mod.rs:505-509`).
- Shared helpers in `fetch.rs` used by other FFI statement modules:
  `bulk.rs:1` imports `CursorGuard`, `read_row_status`, `set_pos_lock`,
  `write_row_status`; `exec.rs:1813-1817` uses `complete_set_pos_update` and
  `SetPosTarget`; `statement/mod.rs:516` tests use `set_pos`. `write_row`,
  `read_row_status`, and `write_row_status` are `pub(super)` (`:136`, `:212`,
  `:229`). `FetchScratchGuard` (`:1396`) and `CursorGuard` (`:1434`) are shared
  with the fetch path.
- `sdk/src/odbc/mod.rs` (41 lines) declares the ODBC modules (`:12-32`) and has
  no `stmt` module.
- `sdk/src/odbc/error.rs` (173 lines) defines `OdbcError` (`:31`), `SqlOk`
  (`:94`: `Success`, `WithInfo(Vec<DiagRecord>)`, `NoData`, `NeedData`), and
  `finish`/`finish_session`/`finish_dbc` (`:106`, `:115`, `:128`).
- `sdk/src/sidecar_test_support.rs` (269 lines) implements `FakeSidecarClient`
  (`:24`) and `FakeSidecarConnector` (`:245`); `sdk/src/sidecar.rs:3749-3750`
  declares `pub(crate) mod test_support`, and `sdk/src/sidecar_seam_tests.rs`
  (444 lines) is declared at `sdk/src/sidecar.rs:3753-3754`.
- DP8 status is `open` at `docs/audits/design-patterns/agreed-findings.md:317`
  (`- **Status.** open.`) and in the Grok-only findings table row at `:631`.

## Scope

In scope (behavior-preserving module-boundary refactor; no wire, proto, or
ODBC behavior change):

1. **New statement domain module.** Add `sdk/src/odbc/stmt/mod.rs` and
   `sdk/src/odbc/stmt/fetch.rs`; declare `mod stmt;` (any visibility) in
   `sdk/src/odbc/mod.rs`, and `mod fetch;` (any visibility) in
   `sdk/src/odbc/stmt/mod.rs`. Both files are non-empty.
2. **Move the fetch domain.** Move the non-export fetch logic — at least
   `fetch_forward_only`, `fetch_static`, `fetch_static_remote`,
   `serve_static_buffered_rows`, `request_forward_page`, `request_static_page`,
   `absorb_forward_page`, `write_forward_rows`, `write_fetch_outputs`,
   `fetch_no_data` (and `fetch_rowset`), plus `FetchPlan`, `FetchContract`, and
   `StaticFetch` — out of `sdk/src/odbc/ffi/statement/fetch.rs` into
   `sdk/src/odbc/stmt/fetch.rs`. The moved code takes typed inputs (not raw
   pointers or `SQLHANDLE` tokens at its boundary) and returns
   `Result<SqlOk, OdbcError>` with at least one function carrying that return
   type. The typed-input struct name and internal helper names are the coder's
   choice.
3. **Keep the FFI entrypoints as thin adapters.** `SQLFetch`, `SQLFetchScroll`,
   and `SQLExtendedFetch` stay defined in
   `sdk/src/odbc/ffi/statement/fetch.rs` and delegate to the statement domain
   through `finish`/`finish_dbc`, preserving the exact `SQLRETURN`, SQLSTATE,
   row-status, and diagnostic behavior. `SQLSetPos`, `SQLGetData`,
   `SQLColAttribute*`, `SQLDescribeCol*`, `SQLNumResultCols`, and `SQLRowCount`
   stay in `sdk/src/odbc/ffi/statement/fetch.rs` (other families are follow-up
   tasks).
4. **Drive the moved code with the existing seam.** `sdk/src/odbc/stmt/fetch.rs`
   has a `#[cfg(test)] mod ... { ... }` block with at least one `#[test]` that
   drives the moved fetch domain through the existing
   `crate::sidecar::test_support` `FakeSidecarClient`/`FakeSidecarConnector`
   seam. No new dependency and no new test seam.
5. **File budget.** After the move, `sdk/src/odbc/ffi/statement/fetch.rs` is
   below 3,000 lines (base 3,494).
6. **Behavior preservation.** All existing unit, ABI, SDK conformance, and
   golden tests stay green. No wire, proto, SQLSTATE, diagnostic text, or
   dependency change.
7. **Docs.** The coder updates the DP8 status in
   `docs/audits/design-patterns/agreed-findings.md` only: the `- **Status.**` line in
   `### DP8` (`:317`) must no longer start with `open` and must mention
   fixed/partly fixed, and the Grok-only findings table row (`:631`) must no
   longer say `open`. The architect closes the tracking item and regenerates
   `docs/tracking/items.csv`.

Out of scope:

- The `exec`, `set_pos`, and `bulk` families (follow-up tasks); do not move
  `set_pos`/`SQLSetPos`, `exec_direct`/`run_execute`, or `bulk_operations` in
  this PR. Shared helpers (`write_row`, `read_row_status`, `write_row_status`,
  `FetchScratchGuard`, `CursorGuard`) may move or stay; modules that use them
  must keep compiling.
- No behavior, SQLSTATE, diagnostic, wire-protocol, proto, baseline,
  test-data, conformance, or sample change.
- No new dependency and no `Cargo.toml`/`Cargo.lock` change.
- No `tools/sqlserver-baseline/`, `test-data/expected/`, `proto/`, `samples/`,
  `scripts/`, `docs/archive/deferred/open.md`, `.claude/`, or `docs/tracking/` edit by
  the tester or coder.
- No pin on the typed-input struct name, internal helper names, exact fetch
  test names, or the `SqlOk` representation of multi-record errors (for example
  whether a per-row error is expressed through `SqlOk::WithInfo` or another
  encoding).

## Target contract

- `sdk/src/odbc/stmt/mod.rs` and `sdk/src/odbc/stmt/fetch.rs` exist and are
  non-empty; `sdk/src/odbc/mod.rs` declares `mod stmt;`;
  `sdk/src/odbc/stmt/mod.rs` declares `mod fetch;`.
- `sdk/src/odbc/stmt/fetch.rs` defines `fetch_forward_only`, `fetch_static`,
  `fetch_static_remote`, `serve_static_buffered_rows`, `request_forward_page`,
  `request_static_page`, `absorb_forward_page`, `write_forward_rows`,
  `write_fetch_outputs`, `fetch_no_data`, and the `FetchPlan`/`FetchContract`
  types, and has at least one function returning `Result<SqlOk, OdbcError>`.
- `sdk/src/odbc/ffi/statement/fetch.rs` no longer defines those fetch-domain
  functions, and still defines `SQLFetch`, `SQLFetchScroll`, and
  `SQLExtendedFetch`.
- `sdk/src/odbc/stmt/fetch.rs` uses the existing `FakeSidecarClient`/
  `FakeSidecarConnector` seam and has at least one `#[test]` inside a
  `#[cfg(test)]` module.
- `sdk/src/odbc/ffi/statement/fetch.rs` is below 3,000 lines.
- The DP8 `- **Status.**` line no longer starts with `open` and mentions
  fixed/partly fixed; the Grok-only findings DP8 table row no longer says
  `open`.
- No behavior change: the existing fetch, scroll, extended-fetch, diagnostics,
  and ABI tests stay green.

## Required coder tests

- The red fixture is `test-harness/tests/stmt_fetch_domain.rs` (below); it
  compiles on the current tree and fails until the module exists, the domain
  moves, the seam test exists, the FFI file is under budget, and the DP8 status
  changes.
- In `sdk/src/odbc/stmt/fetch.rs`, add at least one `#[cfg(test)]` unit test
  driven by the existing `FakeSidecarClient`/`FakeSidecarConnector` seam that
  exercises a moved fetch-domain path with typed inputs and a
  `Result<SqlOk, OdbcError>` outcome. The test name and internal shape are the
  coder's choice.
- Keep the existing unit tests green, moving a test with its function when the
  function moves or keeping it reachable through the new module; the
  `test-harness` unit/ABI/conformance suites are the behavior regression
  oracle. No new behavior test is required beyond the seam test.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test stmt_fetch_domain -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/stmt_fetch_domain.rs` is the executable form of this spec.
It compiles on the current tree and is a red structural assertion fixture. It
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent, normalizes
CRLF to LF, strips Rust comments and string-literal contents, and removes
`#[cfg(test)]` items for production scans (the seam test scans with
`#[cfg(test)]` modules kept). It tokenizes cleaned source so whitespace and
line breaks are normalized when scanning for definitions, `mod` declarations,
and `Result<SqlOk, OdbcError>`. It does not pin the typed-input struct name,
internal helper names, the exact seam test name, the `SqlOk` shape of
multi-record errors, or tracking-item closure.

**Fixture revision (DP8 fetch family).** Moving the fetch domain to
`sdk/src/odbc/stmt/fetch.rs` moved calls out of the old
`sdk/src/odbc/ffi/statement/` scan root of two existing structural tests.
Both now scan `sdk/src/odbc/ffi/statement/` and `sdk/src/odbc/stmt/` together,
keeping the same assertions and failure messages naming both directories:

- `test-harness/tests/ffi_hot_path.rs::cursor_owns_rowset_rules` — requires
  `Cursor::{next_rowset, needs_page, absorb}` calls, `RowsetStep` usage, and
  the negative `cursor.last_result_row` direct-access check over the combined
  statement layer (the moved calls now live in `sdk/src/odbc/stmt/fetch.rs`).
- `test-harness/tests/stmt_state.rs::state_lock_is_not_held_across_io` — scans
  the combined statement layer for a `Statement` take accessor returning
  `ResultSet`/`StmtState`, a restore accessor, the negative
  `lock_result`/`with_cursor` checks, and `check_no_guard_across_ipc` per file
  (`take_cursor` now lives in `sdk/src/odbc/stmt/fetch.rs`).

The revision changes no behavior assertion and no `sdk/` source; the
structural fixture tests above are unchanged.

| Test | Assertion | Base |
| --- | --- | --- |
| `stmt_fetch_domain_module_exists` | `sdk/src/odbc/stmt/mod.rs` and `sdk/src/odbc/stmt/fetch.rs` exist and are non-empty; `sdk/src/odbc/mod.rs` declares `mod stmt;`; `sdk/src/odbc/stmt/mod.rs` declares `mod fetch;` | red: no `stmt/` module, no `mod stmt;` |
| `fetch_domain_moved_out_of_ffi` | `sdk/src/odbc/stmt/fetch.rs` defines the ten fetch-domain functions, `FetchPlan`/`FetchContract`, and a `Result<SqlOk, OdbcError>` return; `ffi/statement/fetch.rs` no longer defines those functions and still defines `SQLFetch`, `SQLFetchScroll`, `SQLExtendedFetch` | red: functions absent from `stmt/fetch.rs` and present in the FFI file |
| `fetch_domain_uses_fake_sidecar_seam` | `sdk/src/odbc/stmt/fetch.rs` references `FakeSidecarClient`/`FakeSidecarConnector` and has a `#[test]` inside a `#[cfg(test)] mod ... { ... }` | red: file does not exist |
| `fetch_ffi_file_within_budget` | `sdk/src/odbc/ffi/statement/fetch.rs` is below 3,000 lines | red: 3,494 lines |
| `dp8_status_updated` | `### DP8` `- **Status.**` line does not start with `open` and mentions fixed/partly fixed; the Grok-only findings DP8 table row no longer says `open` | red: both say `open` |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY`
  entry, no golden-list change, and no baseline JSON change: there is no
  captured ODBC behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `stmt_fetch_domain_module_exists` | host-only tooling (`replay: none`, `portability: host`) | red: no `sdk/src/odbc/stmt/` module | **green** |
| `fetch_domain_moved_out_of_ffi` | host-only tooling (`replay: none`, `portability: host`) | red: domain functions still in FFI `fetch.rs` | **green** |
| `fetch_domain_uses_fake_sidecar_seam` | host-only tooling (`replay: none`, `portability: host`) | red: `stmt/fetch.rs` missing | **green** |
| `fetch_ffi_file_within_budget` | host-only tooling (`replay: none`, `portability: host`) | red: 3,494 lines | **green** |
| `dp8_status_updated` | host-only tooling (`replay: none`, `portability: host`) | red: `- **Status.** open` and table row `open` | **green** |

## Conflicts / pending

- None. DP8 is a behavior-preserving module-boundary refactor with no ODBC
  reference conflict and no capture dependency.
- Base-state note: the brief's line counts (fetch 3,355, exec 3,244, mod 4,272,
  bulk 1,725) do not match the `21b58a97` tree; this spec and the test use the
  measured values (fetch 3,494, exec 3,369, mod 4,560, bulk 1,803). The budget
  assertion is unchanged (below 3,000).
- The test does not require `FetchPlan`/`FetchContract` to be absent from the
  FFI file (only the ten domain functions); it does require the types to be
  defined in `sdk/src/odbc/stmt/fetch.rs`.
- Tracking-item closure (`docs/tracking/items/2026-12/DP8.md` and
  `docs/tracking/items.csv`) is the architect's commit after the coder's
  implementation and status update; it is not asserted by the structural test.
- Fixture revision (DP8 fetch family, coder round 1): the move to
  `sdk/src/odbc/stmt/fetch.rs` placed the `Cursor::next_rowset`/`needs_page`/
  `absorb`, `RowsetStep`, and `take_cursor` call sites outside the old
  `sdk/src/odbc/ffi/statement/` scan roots of
  `test-harness/tests/ffi_hot_path.rs::cursor_owns_rowset_rules` and
  `test-harness/tests/stmt_state.rs::state_lock_is_not_held_across_io`. Both
  tests now scan `sdk/src/odbc/stmt/` alongside `sdk/src/odbc/ffi/statement/`
  over the combined statement layer with unchanged assertions and negative
  checks. The fixture commit carries a `Fixture-Revision:` trailer.
- Fixture revision (DP8 fetch family, review round 1): the
  `proto_boundary.rs::callers_use_intent_methods` requirement that
  `result_set.column_names(` be called in `sdk/src/odbc/ffi/statement/fetch.rs`
  moved to `sdk/src/odbc/stmt/fetch.rs`, where the fetch domain now calls it;
  the redundant `SQLGetData` `column_names` guard was removed. The fix commit
  carries a `Fixture-Revision:` trailer.
