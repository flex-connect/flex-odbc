# OAuth shared-flight cancellation (Phase 0, host/tooling)

Plan task: `feat-t1-oauth-flight-cancel`. Finding: accepted concurrency finding
T1 (medium) in `docs/audits/concurrency/agreed-findings.md` (`:44-56`, "OAuth
shared-flight wait holds a per-key mutex across network/consent I/O and
ignores cancel"); tracking item `docs/tracking/items/2026-12/T1.md`.

This is a **host/tooling** fixture, not an ODBC function capture. There is no
SQL Server scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change,
no baseline JSON, no `PENDING_REPLAY` work, and no `docs/archive/deferred/open.md`
change. Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`,
`proto/`, `samples/`, `scripts/`, or `docs/archive/deferred/open.md` changes. The
tester changes only this spec and
`test-harness/tests/oauth_flight_cancel.rs`; the coder implements the fix and
the unit tests in `sdk/src/oauth/cache.rs`, `sdk/src/oauth/discovery.rs`,
`sdk/src/odbc/auth/oauth_flow.rs`, and `sdk/src/odbc/connect.rs` (plus test
call sites in `sdk/src/odbc/auth/material.rs`, `sdk/src/oauth/protected_store.rs`,
and `sdk/src/platform/token_store.rs`).

## Reference

- https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlcancelhandle-function?view=sql-server-ver17

No Reference digest is needed: this is a host-local concurrency fix, not an
ODBC function capture. The HY008 mapping for a cancelled host-side connect wait
is already pinned by ADR 0009 decision 11, `AuthError::timeout`
(`sdk/src/auth_error.rs`, `STATE_TIMEOUT = "HY008"`), and the existing
`sdk/src/odbc/auth/oauth_flow.rs` and `sdk/src/odbc/ffi/cancel.rs` tests.
`SQLCancelHandle`'s out-of-band cancel semantics do not change; the fix only
lets a waiter blocked on a shared flight observe an already-signalled
`ConnectCancel`.

## Scope

In scope (host concurrency fix; no wire, server, proto, or ODBC behavior
change):

1. **Cancellable shared-flight waiter in `TokenCache::acquire` and
   `TokenCache::refresh_rejected`.** At the branch base
   `sdk/src/oauth/cache.rs:234-235` locks the per-key `flight` mutex and holds
   it through `fresh()` (`:277`); `:304-305` locks it and holds it through
   `refresh()` (`:333`). A second connection with the same key blocks in
   `flight.lock_recover()` until the leader's acquisition (interactive consent
   up to `DEFAULT_INTERACTIVE_TIMEOUT_MS` = 300,000 ms, or a token POST up to
   `http_timeout` = 30,000 ms) finishes, so a `SQLCancelHandle` on the waiter
   returns only after the leader completes (`connect.rs` checks
   `cancel.is_cancelled()` only after `acquire` returns).
2. **Cancellable shared-flight follower in `DiscoveryCache::acquire`.** At the
   branch base `sdk/src/oauth/discovery.rs:169-175` waits on
   `flight.done.wait_recover(published)` with no cancel check, bounded only by
   the leader's fetch.
3. **Plumb the caller's predicate.** `sdk/src/odbc/auth/oauth_flow.rs` passes
   the caller's cancellation predicate into `discovery` (`resolve_endpoints`),
   `cache.acquire` (in `acquire_oauth2`), and `refresh_rejected` (in
   `refresh_oauth2`, from the refresh context's host-work cancel window).
   `resolve_endpoints` gains the predicate parameter and forwards it into
   `discovery::discover` / `discover_with_cache` (which passes it through to
   `DiscoveryCache::acquire`). Existing test callers of `resolve_endpoints`
   in `sdk/src/odbc/auth/material.rs` (and `sdk/src/oauth/discovery.rs`,
   `sdk/src/odbc/auth/oauth_flow.rs`) are updated for the new parameter.
4. **Keep the post-acquire check in `sdk/src/odbc/connect.rs`.**
   `connect_forwarded_inner_result` keeps reading the DBC `connect_cancel`
   window and returns `SQL_ERROR`/`HY008` (`SqlState::OperationCanceled`)
   when `cancel.is_cancelled()` after building the auth material and before
   `send_connect`; no `connect` request is sent.

Out of scope:

- No change to the `ConnectCancel` window semantics (`begin`/`finish`/
  `close`/`signal`/`is_cancelled`/`wait_timeout`) or the interactive/device
  consent waits; those are existing behavior and regression-pinned.
- No change to `SQLCancelHandle`'s FFI validation, the sidecar cancel path,
  `supports_cancel`, or any wire message.
- No change to token refresh/rejection rules, cache partitioning, TTL,
  protected-store persistence, or discovery parsing/validation.
- No new dependency, no public SDK export, no `Cargo.toml`/`Cargo.lock`
  change, no `.claude/` write.
- No existing test expectation, spec, baseline, or test-data change.
- No change to `docs/archive/deferred/open.md`.

## Target contract

Chosen contract (the finding's smallest proposed fix):

- **Cancellation predicate parameter.** `TokenCache::acquire`,
  `TokenCache::refresh_rejected`, and `DiscoveryCache::acquire` each accept a
  caller-supplied cancellation predicate (for example a closure
  `impl Fn() -> bool`, `&dyn Fn() -> bool`, or `Option<&dyn Fn() -> bool>`).
  Each caller passes its own predicate: a connect cancellation observes its
  own DBC's `ConnectCancel`; a refresh observes `RefreshContext`'s host-work
  window (`host_work_cancelled`). The predicate must not replace the leader's
  work: the leader keeps running and publishes its result when a follower's
  predicate fires.
- **Bounded wait in `TokenCache::acquire` / `refresh_rejected`.** While
  another caller holds the per-key flight, the waiter waits with a bounded
  check (a `try_lock` loop with a short interval, or a condition-variable
  `wait_timeout`/`wait_timeout_recover` loop) that checks the caller's
  predicate and returns `AuthError::timeout(...)` (SQLSTATE `HY008`) promptly
  when cancelled. The cancelled waiter returns without becoming leader, without
  evicting/inserting cache entries, and without releasing or corrupting the
  leader's flight; the leader's acquisition/refresh completes and populates
  the cache for the next caller. A non-cancelled waiter still shares the
  leader's result (existing single-flight behavior) and still re-checks
  `reusable` / `peek` / persisted load after acquiring the flight.
- **Bounded follower wait in `DiscoveryCache::acquire`.** The follower
  branch waits on `flight.done` with `wait_timeout_recover`/`wait_timeout` in
  a loop that checks the cancellation predicate and returns
  `AuthError::timeout(...)` (`HY008`) when cancelled. The leader's fetch keeps
  running and stores the metadata (`store`) and notifies waiters
  (`notify_all`); a later acquisition sees the stored entry. The unbounded
  `flight.done.wait_recover(published)` wait is removed. Leadership, result
  publication, and `LeaderGuard::drop` panic release (publish
  `AuthError::protocol`, notify waiters, remove the flight) are preserved.
- **Plumbing in `oauth_flow.rs`.** `resolve_endpoints` accepts the
  cancellation predicate and passes it into discovery. `acquire_oauth2` passes
  its caller's predicate (`seams.cancel`) into `resolve_endpoints` and
  `cache.acquire`. `refresh_oauth2` passes the context's cancel check into
  `TokenCache::global().refresh_rejected`. The existing post-acquire
  `cancel.is_cancelled()` → `AuthError::timeout` mapping in `acquire_oauth2`
  and the refresh closure's host-work checks stay in place.
- **`connect.rs` keeps the post-acquire cancel check.** After
  `build_connect_auth` (which drives `oauth2_material` → `acquire_oauth2`),
  `connect_forwarded_inner_result` still checks `cancel.is_cancelled()` and
  posts `SqlState::OperationCanceled` (`HY008`) before `send_connect`; no
  `connect` request goes on the wire when the cancel won.
- **Signature call sites.** Existing unit tests and helpers that call
  `TokenCache::acquire`/`refresh_rejected`, `DiscoveryCache::acquire` (via
  `discover_with_cache`/`refetch_with_cache`), or `resolve_endpoints` are
  updated for the new parameter (for example pass a never-cancelled predicate
  `|| false` in non-cancel tests). No test's expected behavior changes.

An equivalent wait shape (named helper, method on a flight type, or inline
loop) is acceptable as long as the wait is bounded, checks the caller's
predicate, returns `AuthError::timeout`, and leaves the leader running. If the
coder believes the structural test excludes a correct shape, the coder raises
the spec/test defect through the architect and the tester revises the
structural assertion (bounded iteration per roadmap); the behavior requirement
above does not change.

## Required coder unit tests

The coder adds behavioral unit tests in the `mod tests` blocks of
`sdk/src/oauth/cache.rs`, `sdk/src/oauth/discovery.rs`, and
`sdk/src/odbc/auth/oauth_flow.rs` (using the existing seams/doubles), covering:

1. **`TokenCache::acquire` waiter cancelled while the leader holds the
   flight.** Thread A enters `acquire` for key K and blocks inside its `fresh`
   closure on a gate; thread B enters `acquire` for the same key with a
   cancellation predicate that is false until the test signals it. Assert B
   returns `Err` with `sql_state == "HY008"` promptly (bounded by a channel
   `recv_timeout` / deadline, not an unbounded join) after the predicate is
   signalled. Then release A's gate: assert A still succeeds, its token is
   published, and a later `acquire` returns the shared token without running
   `fresh` again (leader kept running and later published).
2. **`TokenCache::refresh_rejected` waiter cancelled while the leader holds
   the flight.** Same shape with a seeded rejected entry: leader A blocks
   inside its `refresh` closure; waiter B has a false-then-true predicate.
   Assert B returns `HY008` promptly on the signal; release A and assert A
   still completes its refresh and the rotated/new token is cached.
3. **`DiscoveryCache` follower cancelled while the leader's fetch is
   blocked.** A gated `HttpTransport` holds the leader's `get_json` until the
   test releases it; a follower acquires the same key with a predicate that
   turns true after the follower is waiting. Assert the follower returns
   `HY008` promptly (bounded deadline); release the leader's fetch and assert
   the leader completes, stores the metadata, and a subsequent acquisition
   serves it without a second GET (single-flight preserved).
4. **`oauth_flow` cancel during the shared-flight wait returns HY008
   promptly.** Two cases: (a) `acquire_oauth2` for connection B shares a key
   with a leader connection A whose exchange is gated; signalling B's
   `ConnectCancel` during the wait makes B return `HY008` promptly while A
   still completes; (b) `refresh_oauth2` for a waiter sharing a refresh flight
   with a gated leader has its host-work window signalled during the wait and
   returns `HY008` promptly while the leader completes. Use a bounded wait
   (channel `recv_timeout`/deadline) for the waiter and the leader.
5. **Existing regressions stay green.** The existing cache tests
   (`concurrent_connects_with_one_key_share_one_acquisition`,
   `token_cache_flights_are_pruned_when_idle`,
   `token_cache_keeps_an_active_flight`, and the rest of `oauth::cache::tests`),
   discovery tests (`discovery_refetch_is_single_flight_per_issuer`,
   `discovery_leader_panic_releases_the_flight`, and the rest of
   `oauth::discovery::tests`), and `oauth_flow` F7 cancel tests
   (`the_host_side_acquisition_carries_the_connection_cancel_window`,
   `cancel_before_the_token_post_skips_the_exchange_and_returns_hy008`) stay
   green. Update their call sites for the new parameters without changing
   their assertions.

Bound every wait with a deadline (channel `recv_timeout`, `Instant` deadline
with `try_recv`/polling, or bounded `join` after a gate release); no
unbounded sleeps or joins that can block the test binary if the fix regresses.
Release the leader gate before joining the leader thread, even on assertion
failure paths (use a drop guard or release before asserts).

The structural tests in `test-harness/tests/oauth_flight_cancel.rs` are the red
fixture; the coder's unit tests are the behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc --lib oauth::cache::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib oauth::discovery::tests -- --test-threads=1
cargo test -q -p flex-odbc --lib odbc::auth::oauth_flow::tests -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test oauth_flight_cancel -- --test-threads=1
.\scripts\gate.ps1
```

All must be green after implementation. The existing unit, ABI, SDK
conformance, and golden suites in `gate.ps1` are the behavior regression oracle
and must stay green.

## Test contract

`test-harness/tests/oauth_flight_cancel.rs` is the executable form of this
spec. It is a red structural assertion fixture: five tests fail on the current
tree and pass once the shared-flight waits accept and check the caller's
cancellation predicate with a bounded wait and return `AuthError::timeout`.
Three tests are regression pins that pass on the current tree and must stay
green. It adds no dependencies, reads the four `sdk/src/...` files relative to
`CARGO_MANIFEST_DIR`'s parent, normalizes CRLF to LF, strips Rust comments and
string-literal contents, tokenizes the source, ignores inline `mod tests`
blocks for production assertions, and does not reference driver internals at
compile time, so it compiles on the current tree.

| Test | Assertion | Current tree |
| --- | --- | --- |
| `token_cache_acquire_accepts_cancel_predicate_and_waits_bounded` | `TokenCache::acquire` has a cancellation-predicate parameter, references it, and has a bounded wait path (`try_lock` loop or `wait_timeout`/`wait_timeout_recover` loop) returning `AuthError::timeout`. | red: no predicate parameter, no bounded wait, no timeout error |
| `token_cache_refresh_rejected_accepts_cancel_predicate_and_waits_bounded` | `TokenCache::refresh_rejected` has a cancellation-predicate parameter, references it, and has a bounded wait path returning `AuthError::timeout`. | red: no predicate parameter, no bounded wait, no timeout error |
| `discovery_cache_follower_wait_is_cancellable` | `DiscoveryCache::acquire` has a cancellation-predicate parameter, references it, the wait uses `wait_timeout_recover`/`wait_timeout` in a loop returning `AuthError::timeout`, and no unbounded `wait_recover` remains in `acquire`. | red: no predicate parameter, unbounded `wait_recover` |
| `oauth_flow_threads_cancel_predicate_into_discovery_and_token_acquire` | `resolve_endpoints` has a cancellation-predicate parameter and passes it into discovery; `acquire_oauth2` passes its cancel predicate into `resolve_endpoints` and `cache.acquire`. | red: no predicate on `resolve_endpoints`; predicate not passed |
| `oauth_flow_threads_cancel_predicate_into_refresh_rejected` | `refresh_oauth2` passes its cancel predicate into `TokenCache::global().refresh_rejected`. | red: cancel predicate not passed |
| `connect_keeps_post_acquire_cancel_check` | `connect_forwarded_inner_result` reads `connect_cancel` and checks `cancel.is_cancelled()` conditionally before `send_connect`. | green (regression pin) |
| `token_cache_single_flight_and_prune_behavior_stays_pinned` | `acquire`/`refresh_rejected` still use the per-key `flight` gate, `reusable`, `refresh` (and `fresh` for acquire); `flight` still prunes idle flights (`retain` on `strong_count`); existing single-flight/prune tests remain present. | green (regression pin) |
| `discovery_single_flight_and_panic_release_stay_pinned` | `DiscoveryCache::acquire` keeps `store`/`notify_all`/`published`/leader split; `LeaderGuard::drop` keeps the protocol error, `notify_all`, and flight removal; existing discovery single-flight/panic tests remain present. | green (regression pin) |

The test does not pin the predicate parameter name, type shape (closure,
`dyn Fn`, `Option`, or generic `Fn..() -> bool`), helper name, or whether the
wait is an inline loop or a helper `fn`; a cancel-named parameter, a
`Fn..() -> bool` type, or a param named `predicate` is recognized, and a call
argument referencing a cancel-named identifier/expression is accepted. It
pins only that the predicate is accepted and checked on a bounded wait path
returning `AuthError::timeout`, that discovery's follower wait is condvar
timeout-based, that `oauth_flow` threads the predicate into discovery, the
token cache, and the refresh cache, and that the connect post-acquire check and
existing single-flight/panic-release behavior stay intact.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to ODBC capture. Every test is a host-only
  tooling fixture (`replay: none`, `portability: host`). All run green in
  their own binary after implementation. No SQL Server capture, no baseline
  JSON, no deviation entry in `docs/archive/deferred/open.md`.
- Behavior regression is frozen by the coder's `oauth::cache::tests`,
  `oauth::discovery::tests`, `odbc::auth::oauth_flow::tests`, and the full
  suite in the acceptance commands, which must stay green.

Per-test outcome:

| Test | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `token_cache_acquire_accepts_cancel_predicate_and_waits_bounded` | host-only tooling (`replay: none`, `portability: host`) | red: `acquire` has no cancellation predicate or bounded wait | **green** |
| `token_cache_refresh_rejected_accepts_cancel_predicate_and_waits_bounded` | host-only tooling (`replay: none`, `portability: host`) | red: `refresh_rejected` has no cancellation predicate or bounded wait | **green** |
| `discovery_cache_follower_wait_is_cancellable` | host-only tooling (`replay: none`, `portability: host`) | red: `acquire` has no predicate and waits with `wait_recover` | **green** |
| `oauth_flow_threads_cancel_predicate_into_discovery_and_token_acquire` | host-only tooling (`replay: none`, `portability: host`) | red: predicate not accepted/forwarded | **green** |
| `oauth_flow_threads_cancel_predicate_into_refresh_rejected` | host-only tooling (`replay: none`, `portability: host`) | red: predicate not passed to `refresh_rejected` | **green** |
| `connect_keeps_post_acquire_cancel_check` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |
| `token_cache_single_flight_and_prune_behavior_stays_pinned` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |
| `discovery_single_flight_and_panic_release_stay_pinned` | host-only tooling (`replay: none`, `portability: host`) | green (regression pin) | **green** |

## Conflicts / pending

- None. The T1 fix is a host-local concurrency fix with no ODBC reference
  conflict, no capture dependency, and no wire change.
- The structural test recognizes a cancellation predicate by a cancel-named
  parameter, a `Fn..() -> bool` type, a `predicate`-named parameter, or a
  cancel-named argument expression at the call site. If the coder implements
  an equivalent shape the test does not recognize (for example an
  unrecognized predicate name passed as a bare local variable), the coder
  raises the spec/test defect through the architect and the tester revises
  the structural assertion while keeping the behavior requirement unchanged.
- The coder's behavioral unit tests prove the runtime behavior (prompt HY008
  on a cancelled waiter with the leader still completing and publishing);
  the structural tests alone do not execute the concurrency.
- Per repo workflow, the coder updates T1's status in
  `docs/audits/concurrency/agreed-findings.md` and closes
  `docs/tracking/items/2026-12/T1.md` (regenerating tracking views); the
  tester makes no change to those files.
