# Design-patterns audit — agreed findings

Cumulative ledger of design-patterns-audit findings (`DP` IDs). The audit
zooms in on module-level design: cohesion, coupling, state ownership, dispatch,
error types, and domain placement. It is not the architecture audit (which
owns system-level structure and the `ARC` ledger) and not a runtime-bug audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/design-patterns/design-patterns-map.md` and
`docs/design-patterns/design-patterns-review.md`) are git-ignored.

## Run header

- Date: 2026-12-27.
- Base commit: `2120401d` (worktree HEAD `45489c17`; code identical to the
  base for the audited paths).
- Inputs: `docs/design-patterns/design-patterns-map.md` (cartographer refresh at
  `2120401d`, 63,210 bytes) and `docs/design-patterns/design-patterns-review.md`
  (evaluator; DP001–DP006), both git-ignored snapshots. Prior deliverable recorded
  0 findings.
- Counts: **0 carried open, 0 closed this run, 6 new, 0 disputed; 13
  Grok-reconciliation findings (DP007–DP019: 1 high, 4 medium, 8 low, all open).**
- Reconciliation: one cartographer counter-round re-verified DP001–DP006 in code
  and accepted all six, with metric corrections to DP002 and DP003 and a nuance on
  DP004. No finding was disputed, so no second counter-round ran.
- Grok reconciliation: `.local/grok-reviews/08-design-patterns-review.md`
  (Grok, Pass 8 re-run, reviewed `main` `17758d42`, 2026-12-24) was diffed by
  substance against DP001–DP006 and reconciled 2026-12-27 at worktree HEAD
  `45489c17`. It added DP007–DP019; see the reconciliation section at the end.
- Evidence status: 19 `code-path`, 0 `existing-instrumentation`, 0 `unverified`.
- Owner decisions (2026-12-27): **DP008** — real issue, needs a fix; kept open as
  a finding (not folded into the accepted file-split entry). **DP006** — folded
  into architecture ARC058 (`11-visibility-facade`); marked covered by ARC058.
- No source code, test, spec, baseline, configuration, or queue state changed
  in this task.

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| DP001 | medium | DP-STATE | `code-path` | Cursor checkout/restore has no generation, so `restore_cursor` can resurrect a closed cursor or overwrite a concurrent state change | `sdk/src/odbc/handles/statement.rs`, `sdk/src/odbc/ffi/statement/fetch.rs` |
| DP002 | medium | DP-STATE | `code-path` | `Connection` lifecycle is split across four atomics, two mutexes, and `ConnectCancel`; no connection state enum | `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/connect.rs` |
| DP003 | medium | DP-COHESION | `code-path` | `setup_engine/dialog.rs` is a 7,409-line god module mixing dialog model, Win32 adapter, and test hooks | `sdk/src/setup_engine/dialog.rs` |
| DP004 | medium | DP-COUPLING | `code-path` | Production module cycles remain in the `odbc` SCC and `config <-> odbc` | `sdk/src/config.rs`, `sdk/src/odbc/` |
| DP005 | low | DP-COHESION | `code-path` | `too_many_lines` ratchet scans only `sdk/src`; server crate allows are unratcheted | `test-harness/tests/ffi_hot_path.rs`, `crates/flex-odbc-server/src/` |
| DP006 | low | DP-COUPLING | `code-path` | `live_handles` is `pub` though only tests call it | `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/handles/mod.rs` |
| DP007 | high | DP-STATE | `code-path` | Async execution uses panic unwinding as control flow and runs the entry body twice | `sdk/src/odbc/async_exec.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/ffi/statement/exec.rs` |
| DP008 | medium | DP-COHESION | `code-path` | FFI statement modules still hold the statement domain; `fetch.rs` and `exec.rs` exceed 3,000 lines | `sdk/src/odbc/ffi/statement/` |
| DP009 | medium | DP-COUPLING | `code-path` | Domain code still posts diagnostics and returns `SQLRETURN` as a side effect | `sdk/src/odbc/connect.rs`, `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/ffi/` |
| DP010 | medium | DP-COHESION | `code-path` | Long functions remain: 44 over 120 lines, 4 over 200; 30 `too_many_lines` allows in `sdk/src` | `sdk/src/odbc/attributes.rs`, `sdk/src/odbc/ffi/diagnostics.rs`, `sdk/src/setup_engine/engine.rs`, `sdk/src/connstr.rs` |
| DP011 | medium | DP-COHESION | `code-path` | Mock sidecar `mod.rs` is 10,741 lines with string-based mode dispatch | `test-harness/src/bin/mock_sidecar/mod.rs` |
| DP012 | low | DP-COUPLING | `code-path` | FFI code still passes statement ids as `usize` | `sdk/src/odbc/ffi/common.rs`, `sdk/src/odbc/ffi/catalog.rs`, `sdk/src/odbc/ffi/statement/` |
| DP013 | low | DP-COHESION | `code-path` | `take_cursor` means both "check out" and "discard" | `sdk/src/odbc/ffi/statement/exec.rs`, `sdk/src/odbc/handles/statement.rs` |
| DP014 | low | DP-COUPLING | `code-path` | `Descriptor.diags` is `pub` | `sdk/src/odbc/descriptor/mod.rs` |
| DP015 | low | DP-COUPLING | `code-path` | `TIMEOUT_OVERRIDE_MS` test seam is not behind `test-seams` | `sdk/src/setup_engine/provider.rs` |
| DP016 | low | DP-COUPLING | `code-path` | `Cursor` exposes public fields read directly by statement code | `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/handles/statement.rs` |
| DP017 | low | DP-STATE | `code-path` | `SidecarCapabilities` sits behind a `Mutex` and is cloned on every read | `sdk/src/sidecar.rs` |
| DP018 | low | DP-COUPLING | `code-path` | Wire proto types leak into descriptor and conversion domain data | `sdk/src/odbc/descriptor/mod.rs`, `sdk/src/odbc/descriptor/record.rs`, `sdk/src/odbc/convert/value.rs` |
| DP019 | low | DP-COHESION | `code-path` | A few diagnostic message copies remain | `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/odbc/enumerate.rs`, `sdk/src/odbc/auth/oauth_flow.rs` |

## Findings

### DP001 — medium — DP-STATE — `code-path`

- **Evidence.** `take_cursor` 7 lines (`sdk/src/odbc/handles/statement.rs:1041-1047`),
  `restore_cursor` 29 lines (`:1050-1078`), `CursorGuard` 33 lines
  (`sdk/src/odbc/ffi/statement/fetch.rs:1430-1462`); `StmtState` has no
  generation field (`statement.rs:629-648`). `CursorGuard` is held across fetch
  I/O (`fetch.rs:1486-1522`), while `close_cursor`/`reset_execution`
  (`statement.rs:1272-1278,1791-1797`) and `mark_prepared` (`:1753-1755`) do
  not know a cursor is checked out.
- **Pattern / anti-pattern.** Checkout/restore without a version.
- **Problem.** `take_cursor` removes the `ResultSet` from `StmtState`;
  `restore_cursor` re-installs it by matching the current state. The `Prepared`
  and `Allocated` arms (`:1060-1075`) convert those states back to `Executed`
  when `cursor` is `Some`, so a state change made while the cursor was checked
  out (a concurrent `SQLCloseCursor`/`SQLPrepare`/`SQLFreeStmt`, or a panic
  path) is overwritten and a closed cursor can be resurrected. No generation is
  captured at checkout, so `restore_cursor` cannot tell whether the state it is
  restoring into is the one it took from.
- **Smallest proposed fix.** Add a `generation: u64` to `StmtState`
  (incremented on every transition), return it from `take_cursor`, and have
  `restore_cursor` restore only when the generation matches; otherwise drop the
  cursor.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp1-cursor-generation`).
  `StmtState` carries a generation bumped on every mutation; `take_cursor`
  returns it and `restore_cursor` restores only when it matches, otherwise
  dropping the cursor.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M8 (matched; same
  finding, Medium in Grok's scale). Grok cites `handles/statement.rs:908-941`
  and `ffi/statement/fetch.rs:1224-1255` at `17758d42`; at HEAD the sites are
  `statement.rs:1041-1078` and `fetch.rs:1430-1462`.

### DP002 — medium — DP-STATE — `code-path`

- **Evidence.** `Connection` (`sdk/src/odbc/handles/connection.rs:29-82`)
  carries six lifecycle fields across four atomics and two mutexes plus
  `ConnectCancel`: `connection_id: AtomicU64` (`:36`), `connected: AtomicBool`
  (`:41`), `ever_connected: AtomicBool` (`:45`), `refresh:
  Mutex<Option<Arc<RefreshContext>>>` (`:58`), `connect: ConnectCancel` (`:60`),
  `browse_active: AtomicBool` (`:62`), `session:
  Mutex<Option<Arc<Session>>>` (`:69`); transitions at `:299-321`
  (`is_connected`, `mark_connected`, `take_connected`, `has_ever_connected`,
  `mark_ever_connected`). No connection state enum. Connect ordering:
  `mark_connected` at `sdk/src/odbc/connect.rs:1446` precedes
  `mark_ever_connected` (`:1452`), normalizer (`:1453`), OAuth2 cache key
  (`:1457`), and refresh context (`:1459-1460`); session binds at `:1050` and
  the connection id at `:1051`.
- **Pattern / anti-pattern.** Lifecycle state split across locks and atomics.
- **Problem.** The connection lifecycle (allocated, connecting, connected,
  browsing, disconnected, refreshing) is split across independent atomics and
  mutexes. A reader can observe `connected = true` before the normalizer,
  OAuth2 cache key, and refresh context are recorded, or `browse_active` with a
  stale session; the connect-in-progress window is a separate owner
  (`ConnectCancel`). The `stmt_state.rs` structural test covers only the
  statement, not the connection. Adjacent to architecture DP021 (statement
  lifecycle) but a distinct object; DP021 does not own it.
- **Smallest proposed fix.** Introduce a `ConnectionState` enum behind one
  `Mutex` (or a single `ConnectionLifecycle` struct) with the
  connect/browse/disconnect transitions as methods; keep atomics only for
  lock-free reads if needed.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp2-connection-state`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 L12 (matched in
  substance; Grok rated it a Minor readability nit on `connected`,
  `ever_connected`, and `browse_active`). This ledger keeps Medium because the
  split also covers `refresh`, `session`, and `ConnectCancel` and the connect
  ordering window.

### DP003 — medium — DP-COHESION — `code-path`

- **Evidence.** `sdk/src/setup_engine/dialog.rs` is 7,409 lines total;
  `#[cfg(test)]` module at `:5834`; non-test ~5,833 lines. `DialogModel` struct
  `:284-304` and impl `:306-919` (model layer `:284-1086`), `Win32Dialog`
  `:1088-1127` (40 lines), `#[cfg(windows)]` at `:1129`, `mod win32`
  `:1130-5833` (4,704 lines), `win32::run` `:1910-2079` (170 lines,
  `#[allow(clippy::too_many_lines)]` at `:1909`). Test hooks
  (`set_test_panic`, `set_test_script`, `set_headless`, `record_*`) are
  interleaved in `mod win32` (`:1360-1466`), already inside `#[cfg(test)]`.
- **Pattern / anti-pattern.** God module / mixed responsibilities.
- **Problem.** One file owns the dialog model, the Win32 window procedure and
  control creation, and the test hooks. The architecture ledger's "Accepted by
  design" accepts the Win32 adapter's placement in `setup_engine/dialog.rs`
  (ADR 0005 decision 13), not the monolithic file; `large_file_splits.rs` does
  not cover it. A change to the model or the Win32 adapter requires editing the
  same 5,833-line file.
- **Smallest proposed fix.** Split into `dialog/mod.rs` (model),
  `dialog/win32.rs` (Win32 adapter), and keep the test hooks behind
  `#[cfg(test)]` in the adapter; add a `large_file_splits.rs` guard.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-29, task DP003).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M6 (matched; same
  finding, Medium) and L11 (same file over the 3,000-line budget). Grok cites
  `mod win32` at `:1130-5834`; at HEAD the file is 7,409 lines with the test
  module at `:5834`.

### DP004 — medium — DP-COUPLING — `code-path`

- **Evidence.** Production SCC `{odbc, config, oauth, platform, sidecar,
  session, ipc, transport, launcher, trace, setup_engine}` and internal `odbc`
  SCC `{attributes, convert, descriptor, error, handles, info, result_set}`
  (map DP-COUPLING). Concrete production edges: `sdk/src/config.rs:24-26` ->
  `odbc::{SQLUSMALLINT, info::InfoValue, sql_normalize::SqlDialect}` (callable
  at `config.rs:638,1061,1068`); `odbc/connect.rs:21`, `odbc/enumerate.rs:22`,
  `odbc/handles/env.rs:13`, `odbc/setup_glue.rs:23` -> `config`;
  `odbc/attributes.rs:29-30` -> `descriptor::Descriptor` (callable at `:29`),
  `result_set::{BookmarkMode, CursorType}`; `odbc/descriptor/mod.rs:26,39-40` ->
  `attributes::MAX_ROW_ARRAY_SIZE`, `handles::{Connection, DescriptorParent,
  StmtId, lock}`, `result_set::BookmarkMode`; `odbc/result_set.rs:24` ->
  `descriptor::{ColumnBinding, Descriptor}`; `odbc/error.rs:10,13,15` ->
  `attributes::AttributeError`, `descriptor::DescriptorSetError`,
  `handles::Environment`; `odbc/handles/connection.rs:17` ->
  `odbc::error::finish_dbc` (callable); `odbc/handles/env.rs:23` ->
  `info::InfoValue`; `odbc/info.rs:23` -> `handles::Connection`. Some edges
  (`descriptor/mod.rs:26,40`, `result_set.rs:24`, `handles/env.rs:23`) are
  const/type imports; the cycles are still production, not test-only.
- **Pattern / anti-pattern.** Module cycles / layering inversion.
- **Problem.** These are real production cycles, not test- or type-only edges.
  The architecture ledger's ARC057 fixed `odbc <-> setup_engine`; these remain. A
  change to `attributes` or `descriptor` can ripple through the SCC, and
  `config` (a lower layer) imports `odbc` types.
- **Smallest proposed fix.** Break one cycle per PR. First: move
  `MAX_ROW_ARRAY_SIZE` from `attributes.rs:174` to `odbc/mod.rs` (or a neutral
  `limits` module) so `descriptor/mod.rs:26` no longer imports `attributes`;
  then move `SqlDialect`/`InfoValue`/`SQLUSMALLINT` to a neutral module so
  `config.rs:24-26` no longer imports `odbc`.
- **Scope.** One reviewable PR per cycle.
- **Status.** partly fixed (2026-12-30, task `refactor-dp4-odbc-internal-scc`).
  Broken: `config`, `oauth`, `trace`, and `launcher` no longer have production
  edges to `odbc`; neutral `auth_error`, `sql_dialect`, `odbc_types`,
  `odbc_info`, `redact`, and the `LauncherChannel` trait replace them. The
  internal `odbc` SCC (`async_exec`/`attributes`/`convert`/`descriptor`/
  `error`/`handles`/`info`/`result_set`) is acyclic with neutral
  `attribute_failure`, `binding`, `cursor_mode`, `descriptor_error`,
  `entry_function`, `info_error`, and `sql_types` modules.
  Remaining: `odbc`↔`sidecar` (`functions`/`auth` refresh) and the separate
  internal `odbc` cycle `connect`↔`setup_glue`.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M5 (matched; same
  finding, Medium). Grok lists the same cycles plus `oauth`↔`odbc`,
  `platform`↔`oauth`, `launcher`↔`odbc`, `trace`→`odbc`, and `ffi` cycles;
  this ledger's DP004 evidence covers the `odbc` SCC and `config <-> odbc`.

### DP005 — low — DP-COHESION — `code-path`

- **Evidence.** `Router::call` `crates/flex-odbc-server/src/router.rs:380-643`
  (264 lines, `#[allow(clippy::too_many_lines)]` at `:379`); `Service::dispatch`
  `crates/flex-odbc-server/src/service.rs:62-227` (166 lines, allow at `:61`);
  `test-harness/tests/ffi_hot_path.rs:1399` scans only `sdk/src`; server test
  allows at `router.rs:1554,1818,2366,3047` and
  `crates/flex-odbc-server/tests/server_sdk_router.rs:10`.
- **Pattern / anti-pattern.** `too_many_lines` allow outside the ratchet.
- **Problem.** The `too_many_lines` ratchet (`ffi_hot_path.rs:1349`) only scans
  `sdk/src`, so the server crate's production allows are unratcheted.
  `Router::call` is a 264-line dispatch match; `Service::dispatch` is a 166-line
  pipeline. The lint is `warn` and the gate runs `-D warnings`, so the allows
  are the only thing keeping the gate green; there is no bound on new server
  allows.
- **Smallest proposed fix.** Extend `lint_config_and_ratchet` to
  `crates/flex-odbc-server/src` (and `crates/flex-odbc-proto/src`) with a
  bound, and extract the ten catalog arms in `Router::call` into a helper.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp5-server-ratchet`).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M9 is related but
  distinct: M9 reports long functions and `too_many_lines` allows in `sdk/src`
  (added as DP010); DP005 is the server-crate ratchet coverage gap. Grok does not
  mention the server crate.

### DP006 — low — DP-COUPLING — `code-path`

- **Evidence.** `pub fn live_handles()` at
  `sdk/src/odbc/handles/registry.rs:389`; re-exported `pub` at
  `sdk/src/odbc/handles/mod.rs:34`; only callers
  `sdk/src/odbc/ffi/allocation.rs:491,499,505,513`, all inside `#[cfg(test)]`
  tests.
- **Pattern / anti-pattern.** Over-broad visibility.
- **Problem.** Visibility is wider than the crate/harness needs; the function
  is a test-only count. The memory ledger records `live_handles()` as an
  instrumentation gap (`docs/memory/agreed-findings.md:509`), not a finding; the
  visibility is a design-pattern concern.
- **Smallest proposed fix.** Mark `live_handles` `#[cfg(test)] pub(crate)` and
  remove it from the `pub use` list (or gate the re-export with `#[cfg(test)]`).
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp6-live-handles-visibility`).
  `live_handles` is `#[cfg(test)] pub(crate)` and its re-export is gated with
  `#[cfg(test)]`. From the Grok review reconciliation (Grok 2026-12-24 M7).
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M7 (matched in
  substance; Grok's scope is broader: all handle/registry `pub use` items at
  `handles/mod.rs:24-34`, not only `live_handles`). This ledger keeps DP006
  scoped to `live_handles`; the broader visibility surface is noted in the
  reconciliation.
- **Decision (2026-12-27):** folded into architecture ARC058
  (`11-visibility-facade`). The narrow DP006 `live_handles` visibility was fixed
  directly on 2026-12-28; the broader surface remains with ARC058.

### DP007 — high — DP-STATE — `code-path`

- **Evidence.** `sdk/src/odbc/async_exec.rs:75-77` (`probe_check` calls
  `resume_unwind(Box::new(AsyncProbe))`), `:145-164` (`run_async_capable` sets
  a thread-local `PROBE`, runs `catch_unwind(&body)`, and on `AsyncProbe`
  calls `start_worker`, which runs `body` again), `sdk/src/odbc/handles/env.rs:954,1001,1079`
  (`probe_check()` at the start of `request_on`, `request`, and
  `request_with_refresh_on`), `sdk/src/odbc/ffi/statement/exec.rs:752,848,1026,1123,1346,2360,2883`
  (`run_async_capable` wrappers for `SQLExecDirect(W)`, `SQLPrepare(W)`,
  `SQLExecute`, `SQLMoreResults`, and `SQLDescribeParam`). Contrast:
  `sdk/src/odbc/ffi/catalog.rs:404-407` starts the worker with owned filters
  and no probe.
- **Pattern / anti-pattern.** Exceptions as control flow; hidden re-execution;
  action at a distance.
- **Problem.** Every step the body takes before its first sidecar request runs
  twice: once in the probe, once in the worker. For `SQLExecDirect` that
  includes `clear_statement_diags`, parameter conversion, and
  `begin_exec_direct`, which resets execution state and closes the old cursor.
  Nothing enforces that these steps are repeatable, so a new non-repeatable
  step before the first request runs twice only when async is on. The async
  decision is hidden in the transport send path (`env.rs`): a new request
  helper that forgets `probe_check` runs synchronously, and a helper called
  for a non-async reason during a probe unwinds by mistake. Unwinding runs
  `Drop` code and interacts with the FFI `catch_unwind` firewall. Polling
  depends on a thread-local function name set by the trace wrapper
  (`ffi/trace.rs:92`) and compared as a string with `async_op.tag`
  (`async_exec.rs:226-227`, `handles/statement.rs:906`).
- **Smallest proposed fix.** Use the catalog pattern for all async-capable
  calls: split each entry into a synchronous prepare step (validate, read
  pointers into owned data, return a typed command) and a request step the
  worker runs; pass the function identity as an enum instead of
  `&'static str`.
- **Scope.** One reviewable PR (or one per entry family).
- **Status.** fixed (2026-12-29, task `DP007`). Async-capable entries split into
  a synchronous prepare step with a typed owned command and a request step run
  by the worker; the function identity is an `EntryFunction` enum.
  From the Grok review reconciliation (Grok 2026-12-24 H1); re-verified at HEAD
  `45489c17`.

### DP008 — medium — DP-COHESION — `code-path`

- **Evidence.** `sdk/src/odbc/ffi/statement/`: `fetch.rs` 3,493 lines,
  `exec.rs` 3,260, `mod.rs` 2,767, `catalog.rs` 1,812, `bulk.rs` 1,699,
  `descriptor.rs` 1,233, `attributes.rs` 1,052, `array.rs` 624 (15,940 total).
  Domain logic sits in non-export functions such as `exec_direct`
  (`exec.rs:122`), `run_exec_direct` (`:413`), `run_execute` (`:1362`),
  `finish_data_at_execution` (`:1790`), `set_pos` (`fetch.rs:554`),
  `fetch_forward_only` (`:1467`), `fetch_rowset` (`:1974`), `fetch_static`
  (`:2174`), and `bulk_operations` (`bulk.rs:186`). There is no `odbc::stmt`
  domain module.
- **Pattern / anti-pattern.** Adapter that holds the domain.
- **Problem.** The file split (#803) cut merge conflicts, but the logic is
  still tied to raw pointers, `SQLRETURN`, and the global registry, so it
  cannot be unit-tested without the ABI. `fetch.rs` and `exec.rs` exceed the
  3,000-line budget and are grandfathered
  (`scripts/check-rs-line-budget.ps1`). This overlaps the "Accepted by design"
  entry for the file split (ADR 0003 §4 sub-domain split; ARC056); Grok's
  concern is domain placement, not file size.
- **Smallest proposed fix.** Move the non-export logic into
  `odbc::stmt::{exec, fetch, set_pos, bulk}` that takes typed inputs and
  returns `Result<SqlOk, OdbcError>`; drive it with the existing
  `FakeSidecar` seam.
- **Scope.** One reviewable PR per family.
- **Status.** partly fixed. The fetch family moved to
  `sdk/src/odbc/stmt/fetch.rs`; `exec`, `set_pos`, and `bulk` remain in
  `sdk/src/odbc/ffi/statement/`. From the Grok review reconciliation (Grok
  2026-12-24 M1); re-verified at HEAD `45489c17`. Overlaps the Accepted by
  design entry; see Disputes.
- **Decision (2026-12-27):** real issue, needs a fix; kept open as a finding
  (not folded into the accepted file-split entry). **Status:** partly fixed —
  fetch family moved, remaining families tracked.

### DP009 — medium — DP-COUPLING — `code-path`

- **Evidence.** 35 `Result<_, SQLRETURN>` signatures in `sdk/src/odbc` at HEAD
  (Grok counted 40 at `17758d42`): `ffi/statement/fetch.rs` 13, `connect.rs`
  6, `ffi/common.rs` 5, `ffi/statement/exec.rs` 6, `array.rs` 2, `bulk.rs` 1,
  `descriptor.rs` 1, `result_set.rs` 1. Example: `connect.rs:987-997`
  `session_for_connect` calls `dbc.diags().set(failure.sql_state, ...)` and
  returns `Err(SQL_ERROR)`. `result_set.rs:1156` `get_data` takes
  `diags: &DiagSink` and returns `SQLRETURN` (31 direct `diags.set/push` calls
  in `result_set.rs`). Some are fine: `StmtCtx::resolve` (`ffi/common.rs:105-110`)
  returns `SQL_INVALID_HANDLE` with no diagnostic.
- **Pattern / anti-pattern.** Errors as side effects.
- **Problem.** `Err(SQLRETURN)` hides which diagnostic was posted. Callers
  cannot use `?` into `OdbcError`, and tests must read the sink to know the
  cause.
- **Smallest proposed fix.** Return `Result<T, OdbcError>` (or a small
  `ResolveError` for invalid handles) and let `finish` post the diagnostic.
- **Scope.** One reviewable PR per module family.
- **Status.** partly fixed. The connect module family now returns
  `Result<_, OdbcError>` and posts at caller boundaries; the other families
  remain. From the Grok review reconciliation (Grok 2026-12-24 M3);
  re-verified at HEAD `45489c17`.

### DP010 — medium — DP-COHESION — `code-path`

- **Evidence.** 44 non-test functions in `sdk/src` are over 120 lines, 4 are
  over 200: `attributes.rs:614` `set` (231 lines, allow at `:613`),
  `ffi/diagnostics.rs:281` `SQLGetDiagField` (222, allow at `:280`),
  `setup_engine/engine.rs:661` `run_inner` (216, allow at `:660`),
  `connstr.rs:630` `validate_property` (206, allow at `:629`). Others:
  `fetch_rowset` (`fetch.rs:1974`, 198), `oauth_flow.rs:657` `run` (197, allow
  at `:656`), `plan_connect` (`setup_glue.rs:74`, 179, allow at `:73`). 30
  `#[allow(clippy::too_many_lines)]` sites in `sdk/src` at HEAD (Grok counted
  29 at `17758d42`), and `too_many_arguments` allows (Grok counts 14).
- **Pattern / anti-pattern.** Long Method.
- **Problem.** Long functions are harder to review, and AI edits can break a
  branch that is off screen. The lint is `warn` and the gate runs
  `-D warnings`, so the allows are the only thing keeping the gate green;
  there is no bound on new allows in `sdk/src` (DP005 covers the server crate).
- **Smallest proposed fix.** Split the four functions over 200 lines first,
  and turn the allows into a ratchet that can only go down.
- **Scope.** One reviewable PR per function or family.
- **Status.** fixed (2026-12-28, task `refactor-dp10-long-functions`). From the
  Grok review reconciliation (Grok 2026-12-24 M9); re-verified at HEAD
  `45489c17`.

### DP011 — medium — DP-COHESION — `code-path`

- **Evidence.** `test-harness/src/bin/mock_sidecar/mod.rs` is 10,741 lines at
  HEAD (Grok counted 10,740 at `17758d42`; about 7,395 before its test module
  at `:7396`). Handlers are split into `handlers/*.rs`, but `mod.rs` still
  holds the mode dispatch and reply builders (Grok counts 74 functions). The
  mode list in the header doc (`:9-12`) is a long set of mode strings, and
  `mod.rs` has 78 `mode == "..."` / `starts_with` checks at HEAD (Grok counted
  about 75).
- **Pattern / anti-pattern.** God module; stringly-typed dispatch.
- **Problem.** Most ABI tests depend on this fixture. A typo in a mode string
  is not caught by the compiler, and the file is hard to review.
- **Smallest proposed fix.** Parse `MOCK_SIDECAR_MODE` once into an enum, and
  move the remaining mode handling and reply builders out of `mod.rs`.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-29, task DP011). From the Grok review
  reconciliation (Grok 2026-12-24 M10); re-verified at HEAD `45489c17`.

### DP012 — low — DP-COUPLING — `code-path`

- **Evidence.** `StmtCtx.stmt_id: usize` (`ffi/common.rs:99`),
  `run_catalog_request` `stmt_id: usize` (`ffi/catalog.rs:414`), and many
  `stmt_id: usize` parameters in `fetch.rs`, `exec.rs`, and `bulk.rs` (for
  example `bulk.rs:169,198,355,1378,1389,1400,1601,1613,1633`;
  `fetch.rs:713,734,1036,1259,1470,1707,1771`). `impl From<usize> for
  WireStmtId` (`handles/ids.rs:172`) lets any `usize` become a wire id.
- **Pattern / anti-pattern.** Primitive obsession at the FFI boundary.
- **Problem.** The typed `StmtId`/`WireStmtId` newtypes exist, but FFI helpers
  still pass raw `usize`, so the compiler cannot catch a mix-up between
  statement ids and other integers.
- **Smallest proposed fix.** Thread `StmtId`/`WireStmtId` through the FFI
  helpers and remove the blanket `From<usize>` conversion.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp12-typed-stmt-ids`).
  `StmtCtx.stmt_id` and the FFI helpers take `StmtId`; the blanket
  `From<usize> for WireStmtId` conversion is removed. From the Grok review
  reconciliation (Grok 2026-12-24 L1); re-verified at HEAD `45489c17`.

### DP013 — low — DP-COHESION — `code-path`

- **Evidence.** `exec.rs:2249` `let _ = stmt.take_cursor();` drops the cursor;
  `take_cursor` is also the checkout used by `CursorGuard` (`fetch.rs:1439`)
  and other callers (`ffi/statement/mod.rs:285,837,1896`).
- **Pattern / anti-pattern.** Overloaded method name / ambiguous API.
- **Problem.** `take_cursor` means both "check out" and "discard"; a reader
  cannot tell whether the cursor is restored or dropped.
- **Smallest proposed fix.** Add a `drop_cursor` method for the discard case
  and keep `take_cursor` for checkout.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp13-drop-cursor`).
  `Statement::drop_cursor` discards the open cursor; `take_cursor` stays for
  checkout. From the Grok review reconciliation (Grok 2026-12-24 L2);
  re-verified at HEAD `45489c17`.

### DP014 — low — DP-COUPLING — `code-path`

- **Evidence.** `Descriptor.diags` is `pub` (`descriptor/mod.rs:204`), unlike
  the private handle fields.
- **Pattern / anti-pattern.** Over-broad visibility.
- **Problem.** The diagnostic sink is exposed as a public field, so callers
  can mutate it directly instead of going through the descriptor's methods.
- **Smallest proposed fix.** Make `diags` private and expose the needed
  accessor(s).
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task refactor-dp14-descriptor-diags-private).
  From the Grok review reconciliation (Grok 2026-12-24 L3); re-verified at HEAD
  `45489c17`.

### DP015 — low — DP-COUPLING — `code-path`

- **Evidence.** `setup_engine/provider.rs:35` `static TIMEOUT_OVERRIDE_MS:
  AtomicU64` and `:39` `pub fn set_provider_timeout_override` are not behind
  `test-seams`.
- **Pattern / anti-pattern.** Test seam in production.
- **Problem.** A test-only override ships in release builds and is reachable
  from production code.
- **Smallest proposed fix.** Gate the static and setter with
  `#[cfg(any(test, feature = "test-seams"))]`.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task refactor-dp15-provider-test-seam). From
  the Grok review reconciliation (Grok 2026-12-24 L4); re-verified at HEAD
  `45489c17`.

### DP016 — low — DP-COUPLING — `code-path`

- **Evidence.** `Cursor` has public fields (`result_set.rs:409-418`: `page`,
  `next_row`, `exhausted`, `limit`, `delivered`, ...), read directly in
  `handles/statement.rs:2291-2300` (Grok cites `:2086-2095` at `17758d42`).
- **Pattern / anti-pattern.** Leaky encapsulation.
- **Problem.** Statement code reaches into cursor internals instead of using
  cursor methods, so cursor invariants are not enforced in one place.
- **Smallest proposed fix.** Make the fields private and expose the needed
  methods.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp16-cursor-encapsulation`).
  `Cursor` fields are private and `Statement::forward_fetch_needs_page`
  delegates to `Cursor::forward_fetch_needs_page`. From the Grok review
  reconciliation (Grok 2026-12-24 L5); re-verified at HEAD `45489c17`.

### DP017 — low — DP-STATE — `code-path`

- **Evidence.** `sidecar.rs:220` `capabilities: Mutex<SidecarCapabilities>`;
  `:321-323` `capabilities()` returns `lock(&self.capabilities).clone()`;
  `:315-318` `install_capabilities` clones on write.
- **Pattern / anti-pattern.** Mutable lock for a fixed handshake fact.
- **Problem.** Capabilities are set once at handshake but sit behind a `Mutex`
  and are cloned on every read.
- **Smallest proposed fix.** Use `OnceLock<SidecarCapabilities>` (or an `Arc`
  swap) and return a reference or cheap clone.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp17-capabilities-oncelock`).
  From the Grok review reconciliation (Grok 2026-12-24 L6); re-verified at
  HEAD `45489c17`.

### DP018 — low — DP-COUPLING — `code-path`

- **Evidence.** `descriptor/mod.rs:24` `use flex_odbc_proto::Column`;
  `descriptor/record.rs:79-80` `DescriptorRecord { pub column: Column }`;
  `convert/value.rs:9` imports proto `Cell`/`Column`/`Value` and
  `value_from_cell` (`:35`) works on them.
- **Pattern / anti-pattern.** Wire types leak into domain data.
- **Problem.** Descriptor records and conversion code depend on generated
  proto types, so a wire-schema change ripples into domain modules.
- **Smallest proposed fix.** Map proto `Column`/`Cell`/`Value` to domain types
  at the boundary and keep proto types out of descriptor records and
  conversion.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task `refactor-dp18-proto-boundary`). From the
  Grok review reconciliation (Grok 2026-12-24 L7); re-verified at HEAD
  `45489c17`.

### DP019 — low — DP-COHESION — `code-path`

- **Evidence.** `ffi/statement/bulk.rs:606` `"Invalid string or buffer length"`
  next to `INVALID_LENGTH_MESSAGE` (`diag.rs:62`); `"Sidecar communication
  failed"` built by hand in `connect.rs:745,1092`, `enumerate.rs:371`, and
  `auth/oauth_flow.rs:772,815` (Grok cites `bulk.rs:460`,
  `connect.rs:744,1092`, `enumerate.rs:371`, `oauth_flow.rs:772` at
  `17758d42`).
- **Pattern / anti-pattern.** Duplicated message literals.
- **Problem.** Message copies drift from the shared constants/helpers.
- **Smallest proposed fix.** Use `INVALID_LENGTH_MESSAGE` and the shared
  sidecar-communication message helper.
- **Scope.** One reviewable PR.
- **Status.** fixed (2026-12-28, task refactor-dp19-shared-diag-messages). From
  the Grok review reconciliation (Grok 2026-12-24 L8); re-verified at HEAD
  `45489c17`.

## Disputed — human decision required

None. All six findings were accepted by the cartographer counter-round.

## Withdrawn (low, with evidence)

None this run.

## Rejected (non-actionable)

- **`SQLGetData`/`fetch_static` long functions without a `too_many_lines`
  allow** — refuted: `SQLGetData` is 119 lines (`fetch.rs:2726-2844`);
  `fetch_static` is 145 lines (`:2174-2318`), under the 120 non-empty-line
  threshold after comment stripping; the ratchet test was not run.
- **`Router::call` (264 lines) and `Service::dispatch` (166 lines) as cohesion
  defects** — refuted: one dispatch/pipeline responsibility each with explicit
  allows; the ratchet gap is DP005.
- **`free_environment_object` O(n) registry scan (`registry.rs:230-241`)** —
  refuted: test helper only (`connect.rs:1586-1589`, `sidecar_seam_tests.rs`),
  not a production hot path.
- **`install_type_info_reply` `let _ = env;` unused parameter
  (`ffi/statement/catalog.rs:206`)** — refuted: nit, not a design defect.
- **Candidates owned by other ledgers (no duplicate `DP` ID minted):**
  stringly-typed SQLSTATEs and silent `HY000` fallback (`odbc/error.rs:52-90`,
  `conversion_warning_message` at `ffi/statement/mod.rs:409-414`,
  `operation.sql_state == "HY008"` at `ffi/statement/catalog.rs:165`,
  `RetryPolicy::sql_state` at `auth/oauth_flow.rs:594-608`,
  `SqlState::from_code`/`as_str` at `diag.rs:136-278`) — owned by architecture
  ARC075 / ARC083; statement lifecycle phases outside `StmtState`
  (`statement.rs:811,856-866`) — owned by architecture DP021; `guard` returning
  `SQL_ERROR` without a diagnostic (`ffi/common.rs:19-24`) — owned by FFI
  FFI018 / FFI010.

## Accepted by design (not findings)

- **`FunctionBitmap::from_names` silently drops unknown names
  (`sidecar.rs:84-98`)** — ARC071 accepted `FunctionBitmap` via `functions::id`.
- **`ffi/statement/exec.rs` (3,260 lines) and `fetch.rs` (3,493 lines) mix
  function families** — ADR 0003 §4 sub-domain split; ARC056;
  `ffi_statement_split.rs:1007`.
- **`#[allow(dead_code)]` sites (`ipc/grpc.rs:499`, `transport.rs:363`,
  `handles/env.rs:552,689`)** — drop guard, retained classification field, test
  seams; ARC022 fixed the module-wide allow.
- **Cross-language sample/mock duplication** — architecture ledger "Accepted by
  design"; ARC020 withdrawn.
- **`StmtId::from(usize)` panics on zero (`handles/ids.rs:35-39`)** —
  documented `NonZeroUsize` invariant, tested at `:269-272`.
- **`restore_cursor`/`install_cursor` `unreachable!` (`statement.rs:1076,1101`)**
  — `effective()` never returns `NeedData`; invariant documented.
- **`WireStmtId::from(StmtId)` uses the host token as the wire id
  (`handles/ids.rs:166-170`)** — ARC076 handle newtypes; one conversion site.
- **`operation_status`/`operation_succeeded` fall back to `Unspecified`
  (`odbc/response.rs:18-30`)** — protocol-v1 compatibility, documented at
  `:16-17`.
- **`request_failure` maps `IpcError::Server` to `HY000`
  (`odbc/response.rs:52-53`)** — `Server.code` is a gRPC status, not a
  SQLSTATE; documented at `:32-41`.

## Suggested order

Ranked by maintainability payoff versus risk:

1. **DP001** — medium, contained to `statement.rs`/`fetch.rs`; closes a
   correctness hole (resurrected cursor) and is the smallest state fix.
2. **DP002** — medium, one object (`Connection`); removes split lifecycle state
   and gives the connection the same state-machine shape as the statement.
3. **DP003** — medium, mechanical file split with an existing `large_file_splits`
   pattern; high readability payoff, low behavior risk.
4. **DP004** — medium, one cycle per PR; start with `MAX_ROW_ARRAY_SIZE` then
   `config <-> odbc`; each step is small but touches shared modules.
5. **DP005** — low, extend the ratchet and extract the catalog arms; low risk.
6. **DP006** — low, one-line visibility change; trivial.

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `DP` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `DP`
numbering from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind design-patterns` or
`/design-patterns-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/design-patterns/agreed-findings.md -Prefix DP -BaselineRef HEAD`.

## Grok review reconciliation (2026-12-27)

Provenance: `.local/grok-reviews/08-design-patterns-review.md` (Grok, Pass 8
re-run, reviewed `main` `17758d42`, 2026-12-24). Reconciled 2026-12-27 against
this ledger at worktree HEAD `45489c17` (code identical to audit base
`2120401d`). The review's 23 findings (1 High, 10 Medium, 12 Minor) are diffed
by substance, not ID. Every Grok-only finding was re-verified in code at
`45489c17`. No source, test, spec, baseline, or configuration changed in this
reconciliation.

Counts: **5 matched** (DP001↔M8, DP002↔L12, DP003↔M6/L11, DP004↔M5, DP006↔M7),
**13 Grok-only findings added as DP007–DP019** (H1, M1, M3, M9, M10, L1–L8),
**1 ours-only finding** (DP005; plus ledger entries Grok did not address, listed
below). Two Grok-only findings (M2, M4) and L9 are owned by other ledgers and
were not minted as DP IDs; L10 is covered by an Accepted by design entry.

### Matched findings

| Grok | Grok severity | Deliverable entry | Disposition / note |
|---|---|---|---|
| M8 | Medium | DP001 (open) | Cursor checkout/restore without a generation. |
| L12 | Minor | DP002 (fixed) | Connection lifecycle split across atomics/mutexes; Grok rated it a readability nit, this ledger keeps Medium. |
| M6, L11 | Medium, Minor | DP003 (fixed) | `setup_engine/dialog.rs` god module; L11 is the same file over the 3,000-line budget. |
| M5 | Medium | DP004 (partly fixed) | Production module cycles; Grok lists the same cycles plus `oauth`↔`odbc`, `platform`↔`oauth`, `launcher`↔`odbc`, `trace`→`odbc`, and `ffi` cycles. |
| M7 | Medium | DP006 (fixed) | Handle/registry internals `pub`; Grok's scope is broader than DP006's `live_handles`. |

### Grok-only findings (added as DP007–DP019)

| Grok | New ID | Severity | One line | Status |
|---|---|---|---|---|
| H1 | DP007 | High | Async execution uses panic unwinding as control flow and runs the entry body twice | fixed |
| M1 | DP008 | Medium | FFI statement modules still hold the statement domain; `fetch.rs` and `exec.rs` exceed 3,000 lines | partly fixed |
| M3 | DP009 | Medium | Domain code still posts diagnostics and returns `SQLRETURN` as a side effect | partly fixed |
| M9 | DP010 | Medium | Long functions remain: 44 over 120 lines, 4 over 200; 30 `too_many_lines` allows in `sdk/src` | fixed |
| M10 | DP011 | Medium | Mock sidecar `mod.rs` is 10,741 lines with string-based mode dispatch | fixed |
| L1 | DP012 | Low | FFI code still passes statement ids as `usize` | fixed |
| L2 | DP013 | Low | `take_cursor` means both "check out" and "discard" | fixed |
| L3 | DP014 | Low | `Descriptor.diags` is `pub` | fixed |
| L4 | DP015 | Low | `TIMEOUT_OVERRIDE_MS` test seam is not behind `test-seams` | fixed |
| L5 | DP016 | Low | `Cursor` exposes public fields read directly by statement code | fixed |
| L6 | DP017 | Low | `SidecarCapabilities` sits behind a `Mutex` and is cloned on every read | fixed |
| L7 | DP018 | Low | Wire proto types leak into descriptor and conversion domain data | fixed |
| L8 | DP019 | Low | A few diagnostic message copies remain | fixed |

### Grok-only findings not minted (owned by other ledgers or accepted by design)

| Grok | Substance | Disposition |
|---|---|---|
| M2 | Streamed, bulk, and async phases live outside `StmtState` | Owned by architecture DP021; already recorded in Rejected (no duplicate DP ID). |
| M4 | SQLSTATE is still `&'static str` in four error types with a silent `HY000` fallback | Owned by architecture ARC075 / ARC083; already recorded in Rejected (no duplicate DP ID). |
| L9 | `OdbcError` conversions fall back to `HY000` in silence | Same as M4; owned by architecture ARC075 / ARC083. |
| L10 | Java and C# samples keep hand-written routers | Covered by the Accepted by design entry for cross-language sample/mock duplication (ARC020 withdrawn). |

### Ours-only findings (missed by Grok)

| Deliverable entry | Ours-only finding |
|---|---|
| DP005 | `too_many_lines` ratchet scans only `sdk/src`; server-crate allows are unratcheted. Grok M9 covers long functions and allows in `sdk/src` but does not mention the server crate. |

Grok's progress table also confirms the Dec 17 status: 23 fixed, 10 partly
fixed, 0 fully open. The remaining debt maps to DP001 (old M4/M8), DP003 (old M1
residue), DP004 (old M2 residue), DP007 (new async probe), DP008 (old M1), DP009 (old
E1), DP010 (old A4), and DP011 (old mock size).

### Disputes / uncertainties

- No finding is disputed.
- DP008 (Grok M1) overlaps the "Accepted by design" entry for the
  `ffi/statement/exec.rs` and `fetch.rs` file split (ADR 0003 §4; ARC056). The
  accepted entry addresses file size and function-family mixing; Grok's
  concern is domain placement (no `odbc::stmt` module, logic tied to raw
  pointers and `SQLRETURN`). **Decided 2026-12-27:** real issue, needs a fix;
  kept open as DP008 (not folded into the accepted entry).
- DP002 vs Grok L12: Grok rated the split connection state a Minor readability
  nit; this ledger keeps Medium because the split also covers `refresh`,
  `session`, and `ConnectCancel` and the connect ordering window.
- DP006 vs Grok M7: Grok's M7 is broader (all handle/registry `pub use` items at
  `handles/mod.rs:24-34`); DP006 is scoped to `live_handles`. **Decided
  2026-12-27:** DP006 is folded into architecture ARC058 (`11-visibility-facade`)
  and marked covered by ARC058.
- DP005 vs Grok M9: related but distinct (server-crate ratchet gap vs long
  functions in `sdk/src`); both are open.
- Grok's counts and line numbers are from `17758d42`; at HEAD `45489c17` the
  counts are 35 `Result<_, SQLRETURN>` signatures (Grok 40), 30
  `too_many_lines` allows in `sdk/src` (Grok 29), and 78 mock mode checks
  (Grok about 75). The cited sites were re-verified at HEAD.
- Grok's review is a re-run of the Dec 17 pass; its progress table is
  consistent with this ledger's fresh audit and adds no status change to
  DP001–DP006.

### Suggested order (Grok reconciliation)

1. **DP007** — high; replace the async probe with a prepare/request split (the
   catalog path already shows the shape).
2. **DP001** — medium; guard cursor restore (already first in the main order).
3. **DP002** — medium; connection state enum.
4. **DP004** — medium; break cycles one at a time.
5. **DP009**, **DP008** — medium; return `OdbcError` instead of `SQLRETURN`, then
   move FFI logic into domain modules.
6. **DP003**, **DP010**, **DP011** — medium; split the dialog Win32 module, long
   functions, and the mock sidecar.
7. **DP005**, **DP006**, **DP012–DP019** — low; ratchet, visibility, and minor
   cleanups.
