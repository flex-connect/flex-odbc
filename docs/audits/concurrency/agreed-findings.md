# Concurrency audit — agreed findings

Cumulative ledger of concurrency-audit findings (`CON` IDs). The audit covers
lock ordering, locks held across I/O, cancel/free/fetch races, `Send`/`Sync`,
atomics and memory ordering, async cancellation, task lifetime, and blocking in
async contexts.

The audit is read-only for source, tests, specs, baselines, configuration, and
queue state. Each accepted finding maps to one reviewable PR through the normal
roles. The two stage snapshots (`docs/concurrency/concurrency-map.md` and
`docs/concurrency/concurrency-review.md`) are git-ignored.

## Run header

- Date: 2026-12-27.
- Base commit: `2120401d` (worktree HEAD `77c3451c`; the diff since base is
  docs/CI/perf-tool only, not concurrency-relevant).
- Inputs: `docs/concurrency/concurrency-map.md` (cartographer),
  `docs/concurrency/concurrency-review.md` (evaluator), and the committed
  ledger below. No source, test, spec, baseline, or configuration changed.
- Counts: **0 carried open, 0 closed this run, 10 new, 0 disputed.**
- New this run: **CON001** (medium, `T-LOCK`, OAuth shared-flight wait not
  cancellable), **CON002** (medium, `T-RACE`, cancel lost in the pre-publish
  window), **CON003** (medium, `T-RACE`, cancelled queued request not woken),
  **CON004**–**CON010** (low).
- Prior ledger: the committed deliverable recorded no prior `CON` IDs; nothing
  to re-verify.
- Rejected after review (2026-12-30): **CON006** — not a valid ODBC client case;
  PR #1149 closed. Four rejected candidates that cited DM serialization
  (`gate_and_poll` `async_tag`/`poll_async`, `Connection::release`/
  `SQLDisconnect` double teardown, `SQLSetEnvAttr` ODBC_VERSION vs `alloc_dbc`,
  `Statement` fetch scratch/cursor take/restore) are re-rejected on the
  same-connection client-serialization rule, not DM serialization.

## Accepted

| ID | Sev | Category | Evidence | One line | Owning area |
|---|---|---|---|---|---|
| CON001 | medium | T-LOCK | code-path | OAuth shared-flight wait holds a per-key mutex across network/consent I/O and ignores cancel | `sdk/src/oauth` |
| CON002 | medium | T-RACE | code-path | Cancel during the pre-publish window (reopen, marker drop) is lost | `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs` |
| CON003 | medium | T-RACE | code-path | `cancel_queued` sets the flag without waking the slot waiter | `sdk/src/session.rs`, `sdk/src/sidecar.rs` |
| CON004 | low | T-LOCK | code-path | `trace::WRITER_MUTEX` held across file I/O | `sdk/src/trace.rs` |
| CON005 | low | T-RACE | code-path | `restore_connections_on` vs concurrent DBC free leaks a sidecar connection | `sdk/src/odbc/handles/env.rs` |
| CON007 | low | T-RACE | needs-measurement | Java `scheduleIdleClose` `future[0]` publication race | `samples/java-sample` |
| CON008 | low | T-RACE | code-path | Mock `report_line`/`record_connection_string` append race | `test-harness/src/bin/mock_sidecar` |
| CON009 | low | T-RACE | code-path | `Channel::reserve_notice` bypasses `stop_claim` | `sdk/src/odbc/handles/channel.rs` |
| CON010 | low | T-RACE | code-path | `enumerate::establish` lacks the launcher `establishing` guard | `sdk/src/odbc/enumerate.rs` |

### CON001 — medium — `T-LOCK` — `code-path`

- **Evidence.** `sdk/src/oauth/cache.rs:234-235` (`TokenCache::acquire` locks
  the per-key `flight` mutex and holds it through `fresh()` at `:277`),
  `:304-305` (`refresh_rejected` locks it through `refresh()` at `:333`);
  `sdk/src/oauth/discovery.rs:169-175` (follower waits on `flight.done`);
  `sdk/src/odbc/auth/oauth_flow.rs:231-237` (no cancel predicate passed into
  `acquire`); `sdk/src/odbc/connect.rs:936` (cancel checked only after
  `acquire` returns); timeouts `sdk/src/oauth/config.rs:23,25`
  (`DEFAULT_INTERACTIVE_TIMEOUT_MS` 300,000 ms; `http_timeout` 30,000 ms).
- **Interleaving.** Thread A (connection A) calls `TokenCache::acquire` for key
  K and holds the per-key `flight` mutex across `fresh()`/`refresh()`
  (interactive browser/device consent, up to 300 s, or a network POST). Thread
  B (connection B, same key K) calls `acquire` and blocks at
  `flight.lock_recover()` (`cache.rs:235`). Thread C calls
  `SQLCancelHandle(SQL_HANDLE_DBC, dbc_B)`; `cancel_handle_impl`
  (`ffi/cancel.rs:95-108`) sees `in_connect`, `cancel_on` returns `NoOperation`
  (no sidecar request in flight), and `ConnectCancel::signal` sets B's
  `cancelled` flag and notifies B's condvar. B is blocked on a
  `std::sync::Mutex`, not that condvar, so it stays blocked until A releases
  the flight lock. Only then does `connect_forwarded_inner_result` check
  `cancel.is_cancelled()` at `connect.rs:936` and return HY008. The same class
  exists in `DiscoveryCache::acquire`: a follower waits on `flight.done`
  (`discovery.rs:169-175`) with no cancel check, bounded by `http_timeout`.
- **Consequence.** A cancelled connect can hang up to the leader's acquisition
  time (up to 300 s for interactive consent; 30 s for discovery) before
  returning HY008. A non-interactive connect (`allow_interactive=false`) can
  block behind another connection's interactive consent.
- **Problem.** The shared-flight wait is not cancellable; the caller's
  `ConnectCancel` is only checked inside the leader's closures and after
  `acquire` returns.
- **Smallest proposed fix.** Pass the caller's cancellation predicate into
  `TokenCache::acquire`/`refresh_rejected` and `DiscoveryCache::acquire`; wait
  on a condvar with a short timeout (or a `try_lock` loop) that checks the
  predicate and returns `AuthError::timeout` (HY008) when cancelled, leaving
  the leader running.
- **Scope.** One reviewable PR (`sdk/src/oauth/cache.rs`,
  `sdk/src/oauth/discovery.rs`, `sdk/src/odbc/auth/oauth_flow.rs`,
  `sdk/src/odbc/connect.rs`).
- **Status.** fixed (2026-12-29, task `feat-t1-oauth-flight-cancel`) —
  `TokenCache::acquire` and `refresh_rejected` wait for the per-key flight with
  a bounded `try_lock` loop that checks the caller's cancellation predicate and
  returns `AuthError::timeout` (HY008) while the leader keeps running
  (`sdk/src/oauth/cache.rs`); `DiscoveryCache::acquire` waits on `flight.done`
  with `wait_timeout_recover` in a bounded cancel-checking loop
  (`sdk/src/oauth/discovery.rs`); `oauth_flow` threads the connect/refresh
  predicate through `resolve_endpoints`, `cache.acquire`, and
  `refresh_rejected` (`sdk/src/odbc/auth/oauth_flow.rs`); the post-acquire
  cancel check in `sdk/src/odbc/connect.rs` stays; tests
  `acquire_waiter_cancel_returns_hy008_while_the_leader_publishes`,
  `refresh_rejected_waiter_cancel_returns_hy008_while_the_leader_rotates`,
  `discovery_follower_cancel_returns_hy008_while_the_leader_fetches`,
  `acquire_oauth2_waiter_cancel_returns_hy008_while_the_leader_exchanges`,
  `refresh_oauth2_waiter_cancel_returns_hy008_while_the_leader_refreshes`, and
  `test-harness/tests/oauth_flight_cancel.rs`.

### CON002 — medium — `T-RACE` — `code-path`

- **Evidence.** `sdk/src/sidecar.rs:429-437,470-475`; `sdk/src/odbc/handles/env.rs:791-797,993-1011`;
  `sdk/src/odbc/connect.rs:936,1258,1418-1450,200-257`.
- **Interleaving.** (a) A request calls `acquire_on` (`env.rs:791-797`), which
  may reopen an idle-closed channel (`connect_sidecar` + handshake, up to the
  30 s handshake deadline) before `request_as` enqueues the queued marker
  (`sidecar.rs:416-418`). A cancel during the reopen finds no queued marker
  and no in-flight record (`plan_cancel` → `NoOperation`); for a connect,
  `cancel_handle_impl` signals `ConnectCancel`, but `send_connect`/
  `browse_connect` do not check `is_cancelled()` after `acquire_on` (the last
  checks are `connect.rs:936,1258`; `browse_connect` at `connect.rs:200-257`
  has none). The request then proceeds and can succeed. (b) `request_as` drops
  the queued marker at `sidecar.rs:437` before publishing the in-flight record
  at `sidecar.rs:473`; a cancel in that window (including
  `check_request_size` encoding) finds neither and is lost. (c) If
  `acquire_until` (`sidecar.rs:429`) returns `Timeout` after `cancel_queued`
  tripped the marker, `request_as` returns `Timeout` (HYT00) instead of
  `Cancelled` (HY008).
- **Consequence.** A cancel acknowledged with `SQL_SUCCESS` is lost; the
  connect/statement operation proceeds (and can block for the reopen + login
  timeout) instead of returning HY008. `SQLBrowseConnect` never checks
  `ConnectCancel` at all; `SQLDisconnect`/`SQLSetConnectAttr`/`SQLGetInfo`/
  `SQLEndTran` and statement requests have the same reopen window.
- **Problem.** The cancel marker is registered too late (after `acquire_on`)
  and dropped too early (before `publish_in_flight`); the connect path's
  host-side signal is not checked after `acquire_on`.
- **Smallest proposed fix.** Keep the queued marker until the in-flight record
  is published and check it inside `write_after`'s `publish` closure; on
  `acquire_until` error, return `Cancelled` if the marker is tripped; for the
  connect path, check `ConnectCancel` after `acquire_on` (or register the
  queued marker before `acquire_on`).
- **Scope.** One reviewable PR (`sdk/src/sidecar.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/connect.rs`).
- **Status.** fixed (2026-12-29, task `feat/t2-cancel-pre-publish-window`) —
  the queued marker survives until the in-flight record is published and is
  checked inside `write_after`'s publish closure under the writer lock, a
  tripped marker reports `Cancelled` on `acquire_until` expiry, `Sidecar::cancel`
  serializes the queued trip and in-flight read with that lock, the environment
  session registers the queued marker before `acquire_on` and `cancel_on` trips
  it even without an open channel, `restore_connections_on` skips unbound
  connection id `0`, and the connect/browse path checks `ConnectCancel` after
  `ensure_connect_sidecar`; a connection cancel also trips a queued request on
  that connection with a statement-scoped target (connection-scope attribute
  requests use statement id `0`), the request helpers zeroize a secret-bearing
  body when `acquire_on` fails, and `Sidecar::cancel`'s writer-lock wait is
  covered directly; tests
  `cancel_before_the_in_flight_record_is_published_returns_cancelled_without_a_frame`,
  `queued_cancel_wakes_the_slot_waiter_and_returns_cancelled_promptly`,
  `cancel_during_a_reopen_trips_the_queued_request_and_cancels_it_without_a_frame`,
  `connection_scope_set_attribute_cancel_during_a_reopen_returns_cancelled_without_a_frame`,
  `connect_cancelled_during_the_reopen_sends_no_alloc_connect_or_connect_frame`,
  `browse_connect_cancelled_during_the_reopen_sends_no_alloc_connect_or_browse_frame`,
  `cancel_waits_for_the_writer_lock_and_then_trips_the_queued_marker`.

### CON003 — medium — `T-RACE` — `code-path` — fixed

- **Evidence.** `sdk/src/session.rs:337-361,531-541`; `sdk/src/sidecar.rs:429-436`.
- **Interleaving.** Thread A holds the data slot (a long query/connect). Thread
  B's request is queued in `Slot::acquire_until` (`session.rs:337-361`),
  waiting on `Slot.available`. Thread C calls `SQLCancel`/`SQLCancelHandle`
  targeting B; `Session::cancel_queued` (`session.rs:531-541`) sets the queued
  entry's `cancelled` flag but does not notify `Slot.available`. B stays in
  `wait_timeout_recover` until A releases the slot or B's deadline (the
  transport backstop, 300 s, when the operation has no ODBC deadline). Only
  then does `request_as` check `queued.is_cancelled()` (`sidecar.rs:431`) and
  return `Cancelled` (HY008).
- **Consequence.** A cancelled queued request is not "tripped in place" as
  `.claude/rules/odbc-connect.md:59-61` requires; it can hang behind a long
  query for the query duration or the 300 s backstop. The cancel returns
  `SQL_SUCCESS`.
- **Problem.** `cancel_queued` sets the flag without waking the slot waiter;
  `acquire_until` does not observe the flag.
- **Smallest proposed fix.** Have `cancel_queued` notify `Slot.available` and
  have `acquire_until` check the queued entry's cancelled flag in its wait
  loop (or wait on a combined condvar), returning `Cancelled` promptly.
- **Scope.** One reviewable PR (`sdk/src/session.rs`, `sdk/src/sidecar.rs`).
  Related to architecture ARC048 (fixed); this is a residual gap in that fix.
- **Status.** fixed (2026-12-29, task `feat/t3-cancel-queued-wakeup`) —
  `Session::cancel_queued` collects the matched queued flags, releases the
  entries lock, and stores them and notifies `Slot.available` under the slot
  state lock; `Slot::acquire_until` checks the queued flag under that same lock
  before claiming, drops its ticket with `notify_all`, and returns `Cancelled`
  (HY008) promptly; `Sidecar::request_as` passes the marker's shared flag (or
  the pre-reopen marker) into the wait; the cancel still reports
  `SQL_SUCCESS` and writes no frame; tests
  `queued_cancel_wakes_the_slot_waiter_and_returns_cancelled_promptly`,
  `sidecar_cancel_wakes_a_queued_request_and_reports_success`.

### CON004 — low — `T-LOCK` — `code-path`

- **Evidence.** `sdk/src/trace.rs:360,378-396`.
- **Interleaving.** With tracing enabled, every traced call takes the
  process-global `WRITER_MUTEX` at `trace.rs:378` and holds it across
  `std::fs::metadata`, `remove_file`, `rename`, `OpenOptions::open`, and
  `write_all` (`:379-396`). A slow or blocked trace file (network share,
  antivirus, full disk) blocks every traced call's return, including
  `SQLCancel` (the cancel body runs before `write_call_line`, but the thread
  cannot return or issue further calls).
- **Consequence.** Head-of-line blocking of all traced ODBC calls on trace-file
  I/O.
- **Problem.** A process-global mutex is held across blocking file I/O.
- **Smallest proposed fix.** Move the file I/O to a dedicated trace writer
  thread with a bounded queue; callers enqueue the bounded line non-blocking.
- **Scope.** One reviewable PR (`sdk/src/trace.rs`).
- **Status.** fixed (2026-12-28, task `refactor-t4-trace-writer-io`) —
  `write_call_line` bounds and enqueues non-blocking into a fixed-capacity
  bounded queue (`sdk/src/trace.rs:422-432`); a lazily spawned dedicated
  `std::thread` writer owns the metadata/rotation/open/write I/O
  (`:380-393,439-472`); tests `caller_enqueue_is_non_blocking_and_overflow_lines_are_dropped`
  (`:1254`), `writer_failures_are_ignored_and_callers_do_not_panic` (`:1222`),
  `disabled_or_empty_config_writes_nothing` (`:1006`).

### CON005 — low — `T-RACE` — `code-path`

- **Evidence.** `sdk/src/odbc/handles/env.rs:902,914,922`;
  `sdk/src/odbc/ffi/allocation.rs:217`; `sdk/src/odbc/handles/channel.rs:163-177`;
  `sdk/src/odbc/handles/registry.rs:330-331`.
- **Interleaving.** A reopen's `restore_connections_on` snapshots connections,
  upgrades a DBC, and checks `registry::is_live(id)` (`env.rs:902`). A
  concurrent `SQLFreeHandle(DBC)` runs `dbc.release()` (`allocation.rs:217`;
  the channel is IdleClosed/reopening, so `notify_on` → `reserve_notice`
  returns `NoSession` and sends no `free_connect`) and removes the token from
  the registry (`registry.rs:330-331`). `restore_connections_on` then sends
  `AllocConnect` on the new sidecar (`env.rs:914`) and sets the new connection
  id (`env.rs:922`); the new sidecar connection is never freed.
- **Consequence.** A sidecar connection leaks until the session closes (the
  DBC is gone; no `free_connect` is sent for the new id).
- **Problem.** The `is_live` check is not atomic with the subsequent
  `AllocConnect`/`set_connection_id`.
- **Smallest proposed fix.** Re-check `is_live` after `AllocConnect` and send
  `free_connect` for the new id if the DBC was freed, or hold a
  per-connection free/restore gate.
- **Scope.** One reviewable PR (`sdk/src/odbc/handles/env.rs`).
- **Status.** fixed (2026-12-30, task `refactor-t5-restore-connections-free-race`) —
  `restore_connections_on` re-checks `registry::is_live` after a successful
  `AllocConnect` reply and sends `free_connect` for the new connection id on the
  new sidecar when the DBC was freed concurrently, without failing the restore,
  and returns the restored `(dbc_id, new_connection_id)` pairs
  (`sdk/src/odbc/handles/env.rs:1037-1124`); after `finish_reopen`,
  `install_reopened_sidecar_on` sweeps those pairs and sends `free_connect` on
  the reopened channel for any DBC freed meanwhile
  (`sdk/src/odbc/handles/env.rs:1135-1152`); tests
  `restore_connections_on_frees_the_new_connection_when_the_dbc_is_freed_concurrently`
  (`:3324`), `restore_connections_on_restores_a_live_dbc_without_free_connect`
  (`:3413`), and
  `free_orphaned_restored_connections_frees_a_dbc_freed_after_restore`
  (`:3474`).

### CON007 — low — `T-RACE` — `needs-measurement`

- **Evidence.** `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:249-265`.
- **Interleaving.** `scheduleIdleClose` schedules the task
  (`scheduleWithFixedDelay`, 10 ms initial delay, `IDLE_RECHECK_MILLIS`), then
  assigns `future[0]` (`:250-265`); the task reads/writes `future[0]` at
  `:261-262` from the scheduler thread without synchronization. If the task
  runs before the assignment, `future[0]` is null and the task does not cancel
  itself.
- **Consequence.** The periodic idle task keeps running every 10 ms after
  closing the session; `idleTasks` retains a stale future.
- **Problem.** Unsynchronized publication of the `future[0]` array element
  across threads.
- **Smallest proposed fix.** Use an `AtomicReference<ScheduledFuture<?>>` (or
  a holder with a volatile field) and cancel via it.
- **Measurement.** Reproduce with a Java test (e.g. in `GrpcServerTest`) that
  sets the initial delay to 0 ms (or a stress loop) and asserts the task
  cancels itself; run
  `mvn -B -f samples/java-sample/pom.xml test -Dtest=GrpcServerTest` (full
  Java tier: `mvn -B -f samples/java-sample/pom.xml verify`). Threshold: the
  task must stop within one period (`IDLE_RECHECK_MILLIS`, 10 ms) after close.
  Not run by this audit.
- **Scope.** One reviewable PR (`samples/java-sample`).
- **Status.** fixed (2026-12-31) —
  `IdleCloser` publishes the `ScheduledFuture` through an `AtomicReference`
  (`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcServer.java:202-232`);
  after scheduling, if the task already closed the slot, the returned future
  is cancelled and is not left in `idleTasks`; test
  `idleTaskCancelsItselfWhenItRunsBeforeTheFutureIsPublished`
  (`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java:1095`).

### CON008 — low — `T-RACE` — `code-path`

- **Evidence.** `test-harness/src/bin/mock_sidecar/mod.rs:1908-1932,3881-3895`.
- **Interleaving.** Concurrent mock handlers call
  `report_line`/`record_connection_string` (`:1908-1932`), which open the
  report file with append and `writeln!` without a lock; `writeln!` may issue
  multiple writes, so lines can interleave. `bench_entry` holds `BENCH_CACHE`
  (`:3882-3884`) across build and `report_line` (`:3891-3892`).
- **Consequence.** Flaky report-file assertions in tests; a slow report file
  blocks other `bench_entry` callers.
- **Problem.** No lock around the report-file append; the cache lock is held
  across file I/O.
- **Smallest proposed fix.** A process-global report mutex (or a single writer
  thread) around the append; drop the `BENCH_CACHE` lock before `report_line`.
- **Scope.** One reviewable PR (`test-harness/src/bin/mock_sidecar/mod.rs`).
- **Status.** fixed (2026-12-28, task `refactor-t8-mock-report-race`) —
  `REPORT_LOCK` (`test-harness/src/bin/mock_sidecar/mod.rs:1880`) serializes
  `append_report_line` (`:1911-1922`) used by `report_line` (`:1925`) and
  `record_connection_string` (`:1933`); `bench_entry` releases the
  `BENCH_CACHE` guard before `report_line` (`:3885-3902`); test
  `concurrent_report_lines_are_whole` (`:7774`).

### CON009 — low — `T-RACE` — `code-path`

- **Evidence.** `sdk/src/odbc/handles/channel.rs:163-177,395-404,420-450`.
- **Interleaving.** The launcher idle loop calls `claim_process_stop` (sets
  `stop_claim` when `in_flight == 0 && connected == 0`, `:395-404`). A
  concurrent `notify_on` (e.g., `free_connect` on DBC free) calls
  `reserve_notice` (`:163-177`), which ignores `stop_claim`, sees `Open`,
  increments `in_flight`, and sends the notice. `close_for_process_stop`
  (`:432-449`) does not re-check `in_flight`; it replaces the state with
  `IdleClosed` and shuts the sidecar down while the notice is in flight.
- **Consequence.** The teardown notice is lost and a spurious `08S01` teardown
  failure is recorded on the environment handle.
- **Problem.** `reserve_notice` bypasses the process-stop claim.
- **Smallest proposed fix.** `reserve_notice` returns `NoSession` when
  `stop_claim` is set (or `claim_process_stop` re-checks `in_flight` after
  setting the claim and releases if a notice started).
- **Scope.** One reviewable PR (`sdk/src/odbc/handles/channel.rs`).
- **Status.** fixed (2026-12-28, task `refactor-t9-reserve-notice-stop-claim`) —
  `reserve_notice` returns `Reservation::NoSession` when `stop_claim` is set
  before reserving a slot (`sdk/src/odbc/handles/channel.rs:181-187`); tests
  `claimed_channel_reports_no_session_and_keeps_slot_free` (`:737`),
  `claim_process_stop_and_reserve_notice_never_overlap` (`:776`),
  `process_stop_close_never_runs_with_an_acquired_notice` (`:832`),
  `reservation_outcomes_distinguish_dead_host_only_and_idle_closed` (`:858`).

### CON010 — low — `T-RACE` — `code-path`

- **Evidence.** `sdk/src/odbc/enumerate.rs:131-194` (`connect_sidecar` at
  `:144`, handshake at `:166`, install at `:168`);
  `sdk/src/launcher.rs:1440-1524` (`idle_loop` gates stop on `establishing` at
  `:1447`); guards exist at `sdk/src/odbc/handles/env.rs:495,541,816`.
- **Interleaving.** `enumerate::establish` calls `env.connect_sidecar(&plan)`,
  runs the handshake, then `env.install_probe_session` (which registers the
  channel). It does not hold `launcher::establishing`. With
  `SidecarIdleTimeoutMs` configured, the launcher idle loop can see
  `connected == 0`, `establishing == 0`, and an expired `idle_deadline` during
  the handshake, and stop the child before the channel is registered.
- **Consequence.** The probe's handshake fails with a transport error (or the
  probe installs a sidecar whose child was terminated).
- **Problem.** The setup-engine establish path lacks the `establishing` guard
  used by `establish_sidecar`/`establish_session`/`reopen`.
- **Smallest proposed fix.** Hold `launcher::establishing` across
  `connect_sidecar` + handshake + `install_probe_session` in
  `enumerate::establish`.
- **Scope.** One reviewable PR (`sdk/src/odbc/enumerate.rs`).
- **Status.** fixed (2026-12-28, task `refactor-t10-enumerate-establishing`) —
  `enumerate::establish` holds the launcher `establishing` guard from
  `plan.launch` before `connect_sidecar` through `install_probe_session`
  (`sdk/src/odbc/enumerate.rs:144`); tests
  `establish_holds_the_launcher_establishing_guard_and_releases_it`
  (`enumerate::tests`),
  `establishing_guard_defers_idle_stop_then_rearms_and_stops_after_timeout` and
  `establishing_release_rearms_the_idle_deadline_only_on_the_last_guard`
  (`launcher::tests`).

## Disputed — human decision required

None. The cartographer accepted all 10 findings in the counter-round; no
finding was rejected or disputed.

## Withdrawn (low, with evidence)

None.

## Rejected (non-actionable)

- **CON006** — low — `T-RACE` — Descriptor free vs
  `SQLSetStmtAttr(APP_ROW_DESC/APP_PARAM_DESC)` associate race
  (`sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/ffi/statement/attributes.rs`).
  Rejected 2026-12-30 (task CON006; PR #1149 closed). The only trigger is two
  threads calling `SQLSetStmtAttr(hstmt, SQL_ATTR_APP_ROW_DESC/APP_PARAM_DESC,
  hdesc)` and `SQLFreeHandle(SQL_HANDLE_DESC, hdesc)` concurrently on the same
  connection: `associate_app_descriptor` is called only from `set_app_descriptor`
  (`attributes.rs:646`), `free_desc` only from `SQLFreeHandle(SQL_HANDLE_DESC)`
  (`registry.rs:538,636`), both handles must be on the same connection
  (`attributes.rs:638-645`), and no internal host thread calls either path.
  ODBC clients serialize calls per connection except out-of-band
  `SQLCancel`/`SQLCancelHandle`; no single-threaded path reaches the race.

Refuted candidates from the evaluator's cold-read pass (the check that killed
each):

- `launcher::Entry::child_has_exited` holds the entry lock across
  `platform::child_exited` (`sdk/src/launcher.rs:1133-1139`): `child_exited` is
  `child.try_wait()` non-blocking (`sdk/src/platform.rs:131-133`); no blocking
  I/O under the lock.
- `launcher::idle_loop` fast-path `is_idle` under the entry lock
  (`sdk/src/launcher.rs:1464-1471`): lock order entry → channel; no path
  channel → entry (`sdk/src/odbc/handles/channel.rs:341-376` drops the data
  lock before launcher calls; `register_channel`/`release` take the entry lock
  only).
- `Channel::install` does not check `stopping`
  (`sdk/src/odbc/handles/channel.rs:140-156`): initial establish happens before
  the env is published; reopen uses `finish_reopen` (`channel.rs:299-323`),
  which checks `stopping` and shuts the sidecar down.
- `Session::install_sidecar` stores `next_request_id` after `channel.install`
  (`sdk/src/odbc/handles/env.rs:246-253`): initial establish is before the env
  is published; `install_reopened_sidecar_on` stores before `finish_reopen`
  (`env.rs:865-868`); the channel data lock in `finish_reopen` provides the
  happens-before for the Relaxed store.
- `Session::dispatch_failure` holds the pending lock across `sender.send`
  (`sdk/src/session.rs:674-682`): the waiter channel is an unbounded `mpsc`;
  `send` is non-blocking.
- `Session::try_cancel_slot` treats poison as acquired
  (`sdk/src/session.rs:788-794`): `PoisonError::into_inner` returns the guard;
  the slot is released on drop.
- `ConnectCancel::finish`/`close` do not notify (`sdk/src/oauth/mod.rs:93-109`):
  `finish`/`close` are called by the connect thread itself; `signal` notifies
  the host-side wait (`oauth/mod.rs:114-122`).
- `async_exec` probe side effects (`sdk/src/odbc/async_exec.rs:139-165`):
  `begin_exec_direct`/`reset_execution`/`clear_prepared`/`restore_requested`/
  `substitute_cursor_type_for_open_cursor` are idempotent; the worker reruns
  the body.
- `gate_and_poll` `async_tag` then `poll_async` race
  (`sdk/src/odbc/async_exec.rs:215-225`): `poll_async` is called only from
  `gate_and_poll` (`async_exec.rs:220`, reached from `guard_with_handle` at
  `ffi/common.rs:52` on the caller's thread) and `SQLCompleteAsync`
  (`ffi/complete_async.rs:77`); the async worker calls `finish_async`
  (`async_exec.rs:123`), not `poll_async`. Both callers require the same
  statement handle on the same connection, and neither is `SQLCancel`/
  `SQLCancelHandle`; no internal host thread calls `poll_async`. ODBC clients
  serialize calls per connection except out-of-band cancel, so the only trigger
  is an invalid client interleaving.
- `Statement::set_cursor_name` lock order
  (`sdk/src/odbc/handles/statement.rs:2049-2073`): `cursor_name_lock` →
  `dbc.statements()` (released) → registry read (released) → sibling
  `cursor_name` → self `cursor_name`; no opposite order.
- `Descriptor::copy_from` lock order (`sdk/src/odbc/descriptor/mod.rs:515-565`):
  source header/records locks are released before self header/records; no
  nested source+target.
- `Statement::reset_execution` state → `array_batch`
  (`sdk/src/odbc/handles/statement.rs:1272-1278`): no path `array_batch` →
  state.
- `Statement::streamed_param_data_step`
  (`sdk/src/odbc/handles/statement.rs:1370-1420`): locks `streamed` only; no
  state → streamed nesting.
- `Session::plan_cancel` in_flight → capabilities
  (`sdk/src/session.rs:642-648`): `install_capabilities` locks capabilities
  only; no opposite order.
- `TransportRuntime::write_after` writer → in_flight
  (`sdk/src/sidecar.rs:1253-1263`): `cancel` releases in_flight before
  `send_cancel` takes the writer; `terminate` releases the writer before
  `clear_in_flight`; no opposite order.
- `Session::dispatch` in_flight → pending (`sdk/src/session.rs:662-666`):
  `request_as` registers pending before `write_after` (writer → in_flight); no
  in_flight → pending nesting.
- `Slot::acquire_until` ticket queue (`sdk/src/session.rs:337-361`): `abandon`
  removes the ticket and `notify_all`; `SlotGuard::drop` sets busy false and
  `notify_all`; `try_acquire` refuses when waiters exist. No lost wakeup on
  slot release (the cancel wakeup is CON003).
- `Channel::idle_loop` lost wakeup (`sdk/src/odbc/handles/channel.rs:568-610`):
  checks `is_idle` under the data lock; `complete`/`connection_*` update under
  the same lock; no race.
- `launcher::Entry::ensure_running` `Spawning` wait
  (`sdk/src/launcher.rs:973-976`): `spawn` returns `Result` and resets `Gone`
  on error; no panic path in normal operation.
- `launcher::Entry::idle_loop` `defer_stop`
  (`sdk/src/launcher.rs:1492-1497,1183-1187`): `defer_stop` clears `stopping`
  and notifies; the deadline stays armed.
- `Connection::release`/`SQLDisconnect` double teardown
  (`sdk/src/odbc/handles/connection.rs:539-553`;
  `sdk/src/odbc/ffi/connection.rs:1176-1281`): `release` is called from
  `free_handle_impl` (`ffi/allocation.rs:209`) and the setup-engine probe/test
  cleanup (`connect.rs:1918` via `enumerate.rs:237`, `setup_glue.rs:657`), the
  latter on a DBC the application never holds; `SQLDisconnect` is the
  application entrypoint. The only application-visible race is concurrent
  `SQLDisconnect` and `SQLFreeHandle(SQL_HANDLE_DBC)` on the same DBC handle,
  which is not `SQLCancel`/`SQLCancelHandle`; no internal host thread calls
  either path. `take_connected` (`connection.rs:422-424`) still ensures one
  `connection_disconnected_on`. ODBC clients serialize calls per connection
  except out-of-band cancel, so the only trigger is an invalid client
  interleaving.
- `SQLSetEnvAttr` ODBC_VERSION vs concurrent `alloc_dbc`
  (`sdk/src/odbc/ffi/env.rs:79-117`;
  `sdk/src/odbc/handles/registry.rs:308-331`): `SQLSetEnvAttr` returns `HY010`
  once any connection exists (`ffi/env.rs:91-98`), and the rule is that
  `SQL_ATTR_ODBC_VERSION` is set before connections are allocated
  (`.claude/rules/odbc-attributes.md:161`); `alloc_dbc` is called only from
  `alloc_connect` (`connect.rs:751,776`) on the application's
  `SQLAllocHandle(SQL_HANDLE_DBC)` thread. The only trigger is concurrent
  `SQLSetEnvAttr(ENV)` and `SQLAllocHandle(DBC, ENV)` on the same environment
  handle, which violates the required ordering and is not
  `SQLCancel`/`SQLCancelHandle`; no internal host thread calls either path. The
  direct-FFI parent/child race is owned by ffi CON011.
- `SQLCancelHandle(DBC)` `in_connect` race
  (`sdk/src/odbc/ffi/cancel.rs:95-108`): advisory; the connect flow checks
  `is_cancelled` at `sdk/src/odbc/connect.rs:936,1258`; the remaining
  pre-publish window is CON002.
- `SQLCancel` STMT `NoOperation` clears DAE/streamed
  (`sdk/src/odbc/ffi/cancel.rs:144-148`): per
  `.claude/rules/odbc-connect.md:65-69`; idempotent when not in DAE.
- `GrpcAbort::close` `block_on` (`sdk/src/ipc/grpc.rs:649-654`): guarded by
  `Handle::try_current().is_err()`; `connect_grpc` `block_on`
  (`grpc.rs:192-195`) is called from sync host threads, not a runtime.
- `GrpcReceiver::recv` holds `results_rx` across blocking `recv`
  (`sdk/src/ipc/grpc.rs:572-599`): only the reader thread locks `results_rx`;
  `close`/`abort` send on the unbounded `results_tx` without locking
  `results_rx`.
- `MockSession` no lock (`test-harness/src/bin/mock_sidecar/mod.rs:7310-7316`):
  the server SDK serializes calls per session; `cancel_scan` reads only the
  token and reports lines; no shared-state race.
- `BENCH_CACHE` held across `build_bench_entry`/`report_line`
  (`test-harness/src/bin/mock_sidecar/mod.rs:3881-3895`): test-only; the
  file-append race is CON008.
- Java `GrpcService.anyOf(...).join()`
  (`samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:107-124`):
  the RPC thread waits until the handler, cancel, or RPC-cancel future
  completes; the handler continues after cancel by design.
- C# `WatchIdle` polls every 10 ms
  (`samples/csharp-sample/src/Server/GrpcServer.cs:311-338`):
  `ConcurrentDictionary`/`Interlocked`; no unsynchronized publication.
- `setup_engine/provider.rs` detached threads on no-job failure
  (`sdk/src/setup_engine/provider.rs:465-467`): the threads read pipes and send
  to unbounded channels; they exit on EOF/close.
- `platform/winhttp.rs` `AbortableRequest` `unsafe impl Send/Sync`
  (`sdk/src/platform/winhttp.rs:344-348`): SAFETY comment; `closed` swap closes
  exactly once.
- `platform/windows.rs` `PINNED_SITES`/`thread_id` atomics
  (`sdk/src/platform/windows.rs:120-158,731-733`): Acquire/Release/SeqCst;
  module pinning.
- `attributes.rs` Relaxed atomics: cross-thread reads happen after thread spawn
  (the async worker); `async_enable` uses Acquire/Release.
- `Statement::diag_row_count` Relaxed: counter with no ordering dependency.
- `Environment::odbc_version_set` Relaxed
  (`sdk/src/odbc/handles/env.rs:524-525,539-541`): set before connections are
  allocated (`SQLSetEnvAttr` returns `HY010` once any connection exists,
  `ffi/env.rs:91-98`); the only cross-thread read is `finish_establish`
  (`env.rs:774`) for a non-default session, which requires a connection
  allocated after the set.
- `Session::next_request_id` Relaxed: uniqueness via `fetch_add`; the reopen
  store is published by the channel data lock in `finish_reopen`.
- `Connection::connection_id`/`connected`/`ever_connected`/`browse_active`
  Acquire/Release (`sdk/src/odbc/handles/connection.rs:300-311,442-454`):
  correct ordering.
- `Session::dead` SeqCst / `auth_failed` Release/Acquire
  (`sdk/src/session.rs:548-550,693-700`): correct.
- `GrpcSender::send` `abort_sent.store(false, Release)`
  (`sdk/src/ipc/grpc.rs:555`): epoch reset for a new request; `run_call` checks
  `abort_sent` after registering the token; a concurrent abort either cancels
  the token or is seen by the check.
- `GrpcAbort::close` `close_sent`/`dead`/`abort_sent`
  (`sdk/src/ipc/grpc.rs:620-633`): idempotent; `send` checks `dead` Acquire.
- `Session::wake_waiters`/`mark_dead` (`sdk/src/session.rs:693-695`): SeqCst;
  waiters woken with `Closed`.
- `Sidecar::notify` deferred path (`sdk/src/sidecar.rs:548-571`): best-effort;
  flushed by the next request; no lost wakeup for a request.
- `Sidecar::send_cancel` timeout abort (`sdk/src/sidecar.rs:717-724`): by
  design (wire-capabilities: missed ack abandons in-flight calls).
- `Channel::finish_reopen` stopping path
  (`sdk/src/odbc/handles/channel.rs:299-323`): shuts the sidecar down; no leak;
  state Open with a shut-down sidecar only while stopping (session torn down).
- `Environment::session_for_location` duplicate establish
  (`sdk/src/odbc/handles/env.rs:338-371`): both establish; the loser shuts down
  its session outside the `sessions` lock; no deadlock.
- `Environment::dissolve`/`Drop` (`sdk/src/odbc/handles/env.rs:1165-1179,1367-1378`):
  snapshots sessions under lock, releases, then shuts down; no lock held across
  join.
- `Connection::session_for_dbc`/`bound_session`: locks `self.session` briefly;
  no nested object locks.
- `Statement::take_fetch_scratch`/`restore_fetch_scratch`/`take_fetch_bindings`/
  `restore_fetch_bindings`/`take_cursor`/`restore_cursor`
  (`sdk/src/odbc/handles/statement.rs:1162-1182,1288-1321`): take/restore under
  the mutex; the fetch holds the value outside the lock. The callers are the
  fetch path (`stmt/fetch.rs:128,179,276,298,313,339`) and statement
  entrypoints (`ffi/statement/mod.rs:759,762,1805,1808,2481,2493,2690,2693,4193,4210,4377,4387,4410,4420`),
  all on the same statement handle; `SQLCancel`/`SQLCancelHandle(STMT)`
  (`ffi/cancel.rs:131-149`) does not touch fetch scratch, bindings, or cursor,
  and no internal host thread calls these paths. The only trigger is concurrent
  non-cancel calls on the same statement/connection, which ODBC clients
  serialize; invalid client interleaving.
- `Statement::descriptor_handles` Acquire/Release
  (`sdk/src/odbc/handles/statement.rs:1266-1268`): correct.
- `Statement::bulk_position_undefined`/`closed_after_execute` Release/Acquire
  (`sdk/src/odbc/handles/statement.rs:1276-1284`): correct.
- `Connection::refresh`/`oauth2_cache_key`/`dbms_cache`/`pre_connect_attributes`/
  `normalizer`/`identity` Mutexes: brief locks; no I/O under lock.
- `Environment::sessions`/`connections`/`odbc_version` Mutexes: brief locks; no
  I/O under lock.
- `Session::pending`/`queued`/`in_flight`/`cancel_slot`/`capabilities` Mutexes:
  brief locks; sends non-blocking.
- `Sidecar::deferred` Mutex: brief lock; sends outside.
- `TransportRuntime::writer` Mutex: short; `publish` under lock; mpsc send
  non-blocking.
- `TransportRuntime::join` (`sdk/src/sidecar.rs:1295-1302`): takes handles
  under lock, joins outside.
- `Channel::stop`/`close_for_process_stop`
  (`sdk/src/odbc/handles/channel.rs:481-493,420-450`): takes the thread handle
  under lock, joins outside.
- `launcher::Entry::reap_exited`/`child_exit_failure`
  (`sdk/src/launcher.rs:1021-1035,1095-1131`): takes the child under lock,
  terminates/logs outside.
- `launcher::Entry::dial` (`sdk/src/launcher.rs:1040-1090`): `self.lock()`
  brief for `started_at`; `child_has_exited` non-blocking.
- `launcher::Entry::ensure_running` (`sdk/src/launcher.rs:938-1017`): spawn
  outside lock; installs under lock; errors reset `Gone`.
- `launcher::Entry::idle_loop` (`sdk/src/launcher.rs:1440-1524`): sets
  `stopping`, drops lock, claims channels, closes, terminates child, re-locks;
  no lock held across terminate/join.
- `launcher::Entry::register_channel`/`connection_opened`/`connection_closed`/
  `request_completed`/`release` (`sdk/src/launcher.rs:1348-1436`): entry lock
  only; no channel lock nested.
- `Channel::complete`/`connection_connected`/`connection_disconnected`
  (`sdk/src/odbc/handles/channel.rs:341-376`): drop the data lock before
  launcher calls.
- `Channel::ensure_thread` (`sdk/src/odbc/handles/channel.rs:495-516`): data
  lock then thread lock; no opposite order.
- `Channel::idle_loop` (`sdk/src/odbc/handles/channel.rs:568-610`): data lock;
  condvar wait releases; replaces Open with IdleClosed under lock; shuts the
  sidecar outside.
- `Channel::begin_reopen_until` (`sdk/src/odbc/handles/channel.rs:237-268`):
  waits on the condvar with a deadline; no lock held across reopen.
- `Environment::reopen` (`sdk/src/odbc/handles/env.rs:815-850`):
  `connect_sidecar` outside the channel lock; `ReopenClaim` clears `reopening`
  on drop.
- `Environment::install_reopened_sidecar_on`
  (`sdk/src/odbc/handles/env.rs:852-881`): handshake/restore outside the
  channel lock; `finish_reopen` under lock.
- `Environment::restore_connections_on`
  (`sdk/src/odbc/handles/env.rs:885-945`): snapshots connections under lock;
  upgrades/checks outside; sends `AllocConnect` on the new sidecar (CON005 for the
  free race).
- `Environment::request_with_refresh_on`
  (`sdk/src/odbc/handles/env.rs:1072-1102`): acquires channel Active, then
  per-attempt session slot; refresh runs without the session slot; no deadlock.
- `Environment::request_with_connection_then_on`
  (`sdk/src/odbc/handles/env.rs:993-1011`): `then` runs while the slot is held;
  `then` marks connected + launcher call; no lock held by the slot guard.
- `Environment::notify_on` (`sdk/src/odbc/handles/env.rs:1022-1046`):
  `reserve_notice` (CON009 for `stop_claim`); `sidecar.notify` try_acquire/defer.
- `Environment::cancel_on` (`sdk/src/odbc/handles/env.rs:1105-1116`):
  `channel.reserve` (no reopen); `sidecar.cancel`.
- `Sidecar::request_as` (`sdk/src/sidecar.rs:407-518`): cleanup on all error
  paths; queued marker dropped at 437 (CON002); `acquire_until` timeout (CON002);
  `write_after` publish+send under the writer lock; `wait_bound`;
  `clear_in_flight_if`.
- `Sidecar::cancel` (`sdk/src/sidecar.rs:662-680`): `cancel_queued` (CON003
  wakeup), `plan_cancel`, `try_cancel_slot`, `send_cancel`.
- `Sidecar::send_cancel` (`sdk/src/sidecar.rs:690-726`): registers waiter,
  writes, waits, aborts on timeout/closed; no lock held across the wait.
- `Sidecar::terminate` (`sdk/src/sidecar.rs:1280-1290`): mark dead, close
  writer, abort close, wake waiters, clear in-flight, join; no lock held across
  join.
- `GrpcAbort::abort`/`close` (`sdk/src/ipc/grpc.rs:608-655`): idempotent;
  bounded wait; `block_on` guarded.
- `run_call` (`sdk/src/ipc/grpc.rs:726-788`): token registered under lock;
  `CallGuard` removes on drop; biased select; abort epoch check.
- `dispatch_loop` (`sdk/src/ipc/grpc.rs:667-676`): spawns `run_call`; dispatch
  task aborted on close.
- `GrpcSender::send`/`GrpcReceiver::recv` (`sdk/src/ipc/grpc.rs:539-599`): dead
  check; unbounded channels; results mutex only reader.
- `Session::dispatch`/`dispatch_failure` (`sdk/src/session.rs:662-682`): clear
  in-flight then pending; non-blocking send.
- `Session::plan_cancel` (`sdk/src/session.rs:642-648`): in_flight then
  capabilities; no opposite order.
- `Session::try_cancel_slot` (`sdk/src/session.rs:654-656,788-794`): poison
  recovered; guard released on drop.
- `Slot::acquire_until`/`try_acquire`/`abandon`/`SlotGuard::drop`
  (`sdk/src/session.rs:337-415`): ticket queue; `notify_all` on release/abandon;
  no lost wakeup on slot release (CON003 for cancel wakeup).
- `QueuedRequest::is_cancelled` Acquire / `cancel_queued` Release
  (`sdk/src/session.rs:204-206,536`): correct.
- `ConnectCancel` (`sdk/src/oauth/mod.rs:82-142`): begin/finish/close/signal/
  wait_timeout; signal notifies; finish/close called by the connect thread.
- `RefreshContext`/`HostWorkGuard`
  (`sdk/src/odbc/auth/oauth_flow.rs:429-536`): host work signal; the refresh
  POST observes the cancel window (`oauth_flow.rs:953-959`).
- `TokenCache::flight` prune (`sdk/src/oauth/cache.rs:426-433`):
  `Arc::strong_count > 1` retains active flights; no two mutexes for the same
  key.
- `TokenCache::acquire`/`refresh_rejected` (`sdk/src/oauth/cache.rs:218-347`):
  flight → entries; no entries → flight; CON001 for the cancel latency.
- `DiscoveryCache::acquire` (`sdk/src/oauth/discovery.rs:116-177`): leader
  fetch outside locks; followers wait on `flight.done`; `LeaderGuard` publishes
  an error on unwind; CON001 for the cancel latency.
- `DiscoveryCache::store` (`sdk/src/oauth/discovery.rs:183-210`): entries lock;
  evicts oldest; no I/O under lock.
- `trace::write_call_line` (`sdk/src/trace.rs:369-397`): CON004 for the lock across
  I/O.
- `ffi/trace.rs` `traced_handle`/`traced_alloc_env`
  (`sdk/src/odbc/ffi/trace.rs:85-180`): body runs before `write_call_line`; no
  handle lock held.
- `ffi/common.rs` `guard`/`guard_with_handle`: panic caught; HY000 recorded;
  `gate_and_poll` before body.
- `ffi/cancel.rs` `cancel_handle_impl` (`sdk/src/odbc/ffi/cancel.rs:86-179`):
  DBC/STMT paths; CON002 for the pre-publish window; CON003 for the queued wakeup.
- `ffi/allocation.rs` `alloc_handle_impl`/`free_handle_impl`: parent/child
  checks; concurrent parent free vs child alloc is ffi CON011.
- `ffi/connection.rs` `SQLDisconnect`/`disconnect_observing`
  (`sdk/src/odbc/ffi/connection.rs:1151-1329`): teardown; `take_connected`; CON002
  for the cancel during reopen.
- `ffi/statement/exec.rs` `run_exec_direct`/`prepare`/`run_execute`/
  `more_results`/`describe_param`: `begin_exec_direct`/`reset_execution` before
  the request; idempotent on probe; CON002 for the cancel during reopen.
- `ffi/statement/fetch.rs` `fetch_rowset`: pre-mutations before `should_start`;
  thread spawn happens-before; CON002 for the cancel during reopen.
- `ffi/statement/attributes.rs` `set_app_descriptor`: the descriptor free race
  is CON006 (rejected: concurrent same-connection calls are not a valid ODBC
  client case).
- `handles/registry.rs` `free`: the descriptor free race is CON006 (rejected);
  ffi CON011 for the parent teardown window.
- `handles/statement.rs` `set_cursor_name`: lock order verified; no opposite
  order.
- `handles/statement.rs` `reset_execution`/`mark_executed`/
  `streamed_param_data_step`: lock order verified.
- `handles/connection.rs` `begin_connect`/`connect_cancel`:
  `ConnectWindowGuard` clears on drop; CON002 for the pre-publish window.
- `handles/env.rs` `session_for_location`/`reopen`/`install_reopened_sidecar_on`/
  `restore_connections_on`/`dissolve`/`Drop`: lock order verified; CON005 for the
  free race; CON010 for the enumerate establish.
- `handles/channel.rs` `install`/`finish_reopen`/`begin_reopen_until`/`stop`/
  `stop_and_take`/`close_for_process_stop`/`idle_loop`/`ensure_thread`: lock
  order verified; CON009 for the `reserve_notice` vs `stop_claim`.
- `launcher.rs` `ensure_running`/`reap_exited`/`dial`/`child_has_exited`/
  `child_exit_failure`/`idle_loop`/`register_channel`/`connection_opened`/
  `connection_closed`/`request_completed`/`release`: lock order verified; CON010
  for the enumerate establish.
- `ipc/grpc.rs` `GrpcSender::send`/`GrpcReceiver::recv`/`GrpcAbort::abort`/
  `close`/`dispatch_loop`/`run_call`: lock order verified; by-design abort-all.
- `session.rs` `Slot`/`Session`: lock order verified; CON002/CON003 for the cancel
  windows.
- `sidecar.rs` `request_as`/`cancel`/`send_cancel`/`notify`/`flush_deferred`/
  `terminate`/`write_after`: lock order verified; CON002/CON003 for the cancel windows.
- `oauth/cache.rs`/`discovery.rs`/`mod.rs`/`oauth_flow.rs`: CON001 for the flight
  wait; lock order verified.
- `trace.rs`: CON004.
- `platform/windows.rs`/`winhttp.rs`/`token_store.rs`: atomics/threads
  verified; by-design detach.
- `samples/java-sample`: CON007; `GrpcSession`/`GrpcService` verified.
- `samples/csharp-sample`: `ConcurrentDictionary`/`Interlocked`; verified.
- `samples/rust-sample`: `Shared<B>` per-session; verified.
- `test-harness/mock_sidecar`: CON008; `MockSession` serialized; verified.
- `crates/flex-odbc-server`: handler lock per-session; cancel out of band;
  `CancelSignal` pending by design; verified.
- `crates/flex-odbc-test-support`: test-only; `--test-threads=1`; verified.

## Accepted by design (not findings)

- Advisory cancellation: a cancel that loses the race returns `SQL_SUCCESS` and
  sends no request (`.claude/rules/odbc-connect.md:47-50`; ADR 0002 §5). Covers
  cancel-vs-completion and cancel-vs-queued-marker races where the request
  already completed.
- One data request in flight per environment (ADR 0002 decision 1;
  `.claude/rules/wire-protocol.md` "Data dispatch is ordered"). Covers the
  per-session slot and the server handler serialization.
- At most one cancel outstanding; a concurrent cancel is advisory
  `SQL_SUCCESS` (ADR 0002 decision 4; `.claude/rules/odbc-connect.md:57-59`).
  Covers `try_cancel_slot` returning `None`.
- `GrpcAbort::abort` cancels all in-flight calls, including a concurrent cancel
  (ADR 0007 decision 3; `.claude/rules/wire-capabilities.md` "A cancel
  transport failure or missed acknowledgement is `08001`; the transport
  abandons the in-flight calls"). Covers a stale cancel timeout aborting a
  newer data request.
- Server `SessionSlot.handler` held across `session.call`/`close`
  (`crates/flex-odbc-server/src/session.rs:406-445`): per-session
  serialization; cancel does not take the handler
  (`.claude/rules/wire-protocol.md` "The server keeps its data slot busy until
  the handler returns").
- `Shared<B>` held across the backend call
  (`samples/rust-sample/src/backend/mod.rs:18-53`): per-session serialization;
  the server SDK serializes calls.
- `CancelSignal::cancelled` stays pending when the sender is dropped
  (`crates/flex-odbc-server/src/session.rs:464-472`): the result branch wins.
- `Presenter::dismiss` detaches after 1 s
  (`sdk/src/platform/windows.rs:817-853`): a message box the user is looking at
  must not block `SQLFreeHandle`; memory MEM004.
- `StderrCapture::finish` detaches after 2 s (`sdk/src/launcher.rs:564-581`):
  bounded drain; memory ledger.
- `DriverConfigFixture` global lock, `EnvGuard`, and `SCRIPTED_*` test seams
  rely on `--test-threads=1`
  (`crates/flex-odbc-test-support/src/driver_config.rs:42-63`; `lib.rs:60-62`;
  CLAUDE.md).
- `SQLCancel` STMT `NoOperation` clears DAE/streamed and resets diag row count
  (`.claude/rules/odbc-connect.md:65-69`).
- `SQLCancelHandle(DBC)` during a statement async op returns `SQL_SUCCESS` and
  does not cancel the statement (the DBC cancel targets the connection;
  `.claude/rules/odbc-connect.md:43-69`).
- `SQLCancel(STMT)` during a mid-session refresh does not signal the refresh
  (the DBC cancel signals host work; `.claude/rules/odbc-connect.md:65-69`;
  ADR 0009 decision 11).

## Already known (owned by other ledgers)

- Registry `free` parent-child non-atomic window
  (`sdk/src/odbc/handles/registry.rs:292-386`; ENV `302-310`, DBC `314-331`,
  STMT `335-348`) — **Owned by ffi CON011** (still open). Also covers a
  concurrent double-free of the same handle (same `get`→check→remove
  non-atomicity).
- Async ODBC worker detached/not joined
  (`sdk/src/odbc/async_exec.rs:108-124`) — **Owned by memory MEM008** (low, open).
- TokenCache/DiscoveryCache entry caps (`sdk/src/oauth/cache.rs:404-417`;
  `sdk/src/oauth/discovery.rs:190-207`) — **Owned by architecture ARC008** (fixed).
- `Presenter` dismiss detach — **Owned by memory MEM004** (fixed).
- `GrpcAbort::close` bounded wait/detach (`sdk/src/ipc/grpc.rs:646-654`) —
  memory ledger notes the bounded wait; not a new `T`.

## Suggested order

Ranked by deadlock and corruption impact:

1. **CON002** — cancel lost in the pre-publish window; affects every request path
   and `SQLBrowseConnect` never checks cancel.
2. **CON003** — cancelled queued request hangs behind the slot holder (up to the
   300 s backstop).
3. **CON001** — cancelled connect hangs behind another connection's shared-flight
   acquisition (up to 300 s interactive consent).
4. **CON009** — teardown notice lost during process stop; spurious `08S01`.
5. **CON005** — sidecar connection leak on reopen vs DBC free.
6. **CON010** — probe handshake can race the launcher idle stop.
7. **CON004** — trace mutex held across file I/O (head-of-line blocking).
8. **CON008** — mock report append race (test flakiness).
9. **CON007** — Java idle-task publication race (needs measurement).

## Cumulative rule

This ledger is append-only. A repeated or scheduled run must merge, not
replace. Re-verify every prior `CON` ID, mark it `fixed` only with evidence, and
never renumber, reuse, or delete an ID. New findings continue the `CON` numbering
from the highest ID in this file.

Run the audit with `.\scripts\audit.ps1 -Kind concurrency` or
`/concurrency-audit`. The guard is
`.\scripts\check-audit-deliverable.ps1 -Deliverable docs/concurrency/agreed-findings.md -Prefix CON -BaselineRef HEAD`.
