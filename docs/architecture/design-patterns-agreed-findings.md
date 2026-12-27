# Design-patterns audit — agreed findings

Cumulative ledger of design-patterns-audit findings (`DP` IDs). The audit
zooms in on module-level design: cohesion, coupling, state ownership, dispatch,
error types, and domain placement. It is not the architecture audit (which
owns system-level structure and the `F` ledger) and not a runtime-bug audit.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/architecture/design-patterns-map.md` and
`docs/architecture/design-patterns-review.md`) are git-ignored.

## Run header

- Date: 2026-12-27.
- Base commit: `2120401d` (worktree HEAD `3d71d3c1`; code identical to the
  base for the audited paths).
- Inputs: `docs/architecture/design-patterns-map.md` (cartographer refresh at
  `2120401d`, 63,210 bytes) and `docs/architecture/design-patterns-review.md`
  (evaluator; DP1–DP6), both git-ignored snapshots. Prior deliverable recorded
  0 findings.
- Counts: **0 carried open, 0 closed this run, 6 new, 0 disputed.**
- Reconciliation: one cartographer counter-round re-verified DP1–DP6 in code
  and accepted all six, with metric corrections to DP2 and DP3 and a nuance on
  DP4. No finding was disputed, so no second counter-round ran.
- Evidence status: 6 `code-path`, 0 `existing-instrumentation`, 0 `unverified`.
- No source code, test, spec, baseline, configuration, or queue state changed
  in this task.

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| DP1 | medium | DP-STATE | `code-path` | Cursor checkout/restore has no generation, so `restore_cursor` can resurrect a closed cursor or overwrite a concurrent state change | `sdk/src/odbc/handles/statement.rs`, `sdk/src/odbc/ffi/statement/fetch.rs` |
| DP2 | medium | DP-STATE | `code-path` | `Connection` lifecycle is split across four atomics, two mutexes, and `ConnectCancel`; no connection state enum | `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/connect.rs` |
| DP3 | medium | DP-COHESION | `code-path` | `setup_engine/dialog.rs` is a 7,409-line god module mixing dialog model, Win32 adapter, and test hooks | `sdk/src/setup_engine/dialog.rs` |
| DP4 | medium | DP-COUPLING | `code-path` | Production module cycles remain in the `odbc` SCC and `config <-> odbc` | `sdk/src/config.rs`, `sdk/src/odbc/` |
| DP5 | low | DP-COHESION | `code-path` | `too_many_lines` ratchet scans only `sdk/src`; server crate allows are unratcheted | `test-harness/tests/ffi_hot_path.rs`, `crates/flex-odbc-server/src/` |
| DP6 | low | DP-COUPLING | `code-path` | `live_handles` is `pub` though only tests call it | `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/handles/mod.rs` |

## Findings

### DP1 — medium — DP-STATE — `code-path`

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
- **Status.** open.

### DP2 — medium — DP-STATE — `code-path`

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
  statement, not the connection. Adjacent to architecture G8-7 (statement
  lifecycle) but a distinct object; G8-7 does not own it.
- **Smallest proposed fix.** Introduce a `ConnectionState` enum behind one
  `Mutex` (or a single `ConnectionLifecycle` struct) with the
  connect/browse/disconnect transitions as methods; keep atomics only for
  lock-free reads if needed.
- **Scope.** One reviewable PR.
- **Status.** open.

### DP3 — medium — DP-COHESION — `code-path`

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
- **Status.** open.

### DP4 — medium — DP-COUPLING — `code-path`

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
  The architecture ledger's G8-2 fixed `odbc <-> setup_engine`; these remain. A
  change to `attributes` or `descriptor` can ripple through the SCC, and
  `config` (a lower layer) imports `odbc` types.
- **Smallest proposed fix.** Break one cycle per PR. First: move
  `MAX_ROW_ARRAY_SIZE` from `attributes.rs:174` to `odbc/mod.rs` (or a neutral
  `limits` module) so `descriptor/mod.rs:26` no longer imports `attributes`;
  then move `SqlDialect`/`InfoValue`/`SQLUSMALLINT` to a neutral module so
  `config.rs:24-26` no longer imports `odbc`.
- **Scope.** One reviewable PR per cycle.
- **Status.** open.

### DP5 — low — DP-COHESION — `code-path`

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
- **Status.** open.

### DP6 — low — DP-COUPLING — `code-path`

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
- **Status.** open.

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
  allows; the ratchet gap is DP5.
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
  G8-21 / G8-29; statement lifecycle phases outside `StmtState`
  (`statement.rs:811,856-866`) — owned by architecture G8-7; `guard` returning
  `SQL_ERROR` without a diagnostic (`ffi/common.rs:19-24`) — owned by FFI
  G5-1 / G5-6.

## Accepted by design (not findings)

- **`FunctionBitmap::from_names` silently drops unknown names
  (`sidecar.rs:84-98`)** — G8-17 accepted `FunctionBitmap` via `functions::id`.
- **`ffi/statement/exec.rs` (3,260 lines) and `fetch.rs` (3,493 lines) mix
  function families** — ADR 0003 §4 sub-domain split; G8-1;
  `ffi_statement_split.rs:1007`.
- **`#[allow(dead_code)]` sites (`ipc/grpc.rs:499`, `transport.rs:363`,
  `handles/env.rs:552,689`)** — drop guard, retained classification field, test
  seams; F22 fixed the module-wide allow.
- **Cross-language sample/mock duplication** — architecture ledger "Accepted by
  design"; F20 withdrawn.
- **`StmtId::from(usize)` panics on zero (`handles/ids.rs:35-39`)** —
  documented `NonZeroUsize` invariant, tested at `:269-272`.
- **`restore_cursor`/`install_cursor` `unreachable!` (`statement.rs:1076,1101`)**
  — `effective()` never returns `NeedData`; invariant documented.
- **`WireStmtId::from(StmtId)` uses the host token as the wire id
  (`handles/ids.rs:166-170`)** — G8-22 handle newtypes; one conversion site.
- **`operation_status`/`operation_succeeded` fall back to `Unspecified`
  (`odbc/response.rs:18-30`)** — protocol-v1 compatibility, documented at
  `:16-17`.
- **`request_failure` maps `IpcError::Server` to `HY000`
  (`odbc/response.rs:52-53`)** — `Server.code` is a gRPC status, not a
  SQLSTATE; documented at `:32-41`.

## Suggested order

Ranked by maintainability payoff versus risk:

1. **DP1** — medium, contained to `statement.rs`/`fetch.rs`; closes a
   correctness hole (resurrected cursor) and is the smallest state fix.
2. **DP2** — medium, one object (`Connection`); removes split lifecycle state
   and gives the connection the same state-machine shape as the statement.
3. **DP3** — medium, mechanical file split with an existing `large_file_splits`
   pattern; high readability payoff, low behavior risk.
4. **DP4** — medium, one cycle per PR; start with `MAX_ROW_ARRAY_SIZE` then
   `config <-> odbc`; each step is small but touches shared modules.
5. **DP5** — low, extend the ratchet and extract the catalog arms; low risk.
6. **DP6** — low, one-line visibility change; trivial.

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `DP` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `DP`
numbering from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind design-patterns` or
`/design-patterns-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/architecture/design-patterns-agreed-findings.md -Prefix DP -BaselineRef HEAD`.
