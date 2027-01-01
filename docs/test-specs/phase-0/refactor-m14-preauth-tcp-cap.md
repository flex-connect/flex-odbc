# Server pre-auth TCP connection cap (Phase 0, tooling)

Plan task: `refactor-m14-preauth-tcp-cap`. Finding: accepted memory finding
M14 (low) in `docs/audits/memory/agreed-findings.md` (Grok Minor 5, "Pre-auth TCP
connections are not capped by `max_connections`").

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-preserving
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, `proto/`,
`samples/`, `scripts/`, or `docs/archive/deferred.md` changes. The tester changes only
this spec and `test-harness/tests/server_preauth_cap.rs`; the coder implements
the cap in `crates/flex-odbc-server/src/server.rs` and
`crates/flex-odbc-server/src/session.rs`, adds the required tests in
`crates/flex-odbc-server/src/tests.rs`, and updates the M14 status in
`docs/audits/memory/agreed-findings.md` only.

## Scope

In scope (behavior-preserving refactor; no wire, server, or ODBC behavior
change):

1. **Cap concurrent pre-auth connections at the listener.** The accept loop in
   `BoundServer::serve` (`crates/flex-odbc-server/src/server.rs`) currently
   spawns a `serve_connection` task for every accepted TCP connection and
   creates a lazy `SessionSlot` (`:146-153`), while `max_connections` is
   checked only when the first authorized call creates the session
   (`crates/flex-odbc-server/src/session.rs:141-159`, `:244-245`). The
   listener must track concurrent pre-auth connections with cap
   `max_connections` (`0` is unlimited). A connection is pre-auth from accept
   until its first authorized call is handled (`authorize` succeeds, at
   `ensure_session`) or it closes.
2. **Accept loop behavior.** After accepting a TCP connection and applying
   keepalive, reserve a pre-auth slot before spawning `serve_connection`. When
   the cap is reached, close the accepted stream immediately (drop it) and
   continue accepting; no task is spawned and no session is created.
3. **Release exactly once.** The pre-auth reservation is released exactly once
   when the connection's first authorized call is handled (after `authorize`
   succeeds, at `ensure_session`) or when the connection closes (channel
   close, idle timeout, shutdown, cleanup). A connection that authenticates and
   is refused by the live-session cap (`ResourceExhausted`) has released its
   pre-auth slot. An unauthenticated call (missing or wrong token) leaves the
   connection pre-auth and does not release its slot.
4. **Live-session cap unchanged.** `max_connections` still caps live
   authenticated sessions; over-cap authorized calls still return
   `ResourceExhausted` and the connection stays open until idle timeout or
   close. Existing tests `max_connections_caps_live_sessions` and
   `zero_max_connections_is_unlimited` must stay green unchanged.
5. **Idle-close unchanged.** A pre-auth connection is closed by `idle_timeout`
   and releases its pre-auth slot. `max_connections = 0` means unlimited
   pre-auth connections too.
6. **Implementation surface.** `crates/flex-odbc-server/src/server.rs`,
   `crates/flex-odbc-server/src/session.rs`, tests in
   `crates/flex-odbc-server/src/tests.rs`, and the M14 status in
   `docs/audits/memory/agreed-findings.md` only. No public API change is required, no
   new dependency, no wire/proto change, no ODBC behavior change.

Out of scope:

- No wire-protocol change: no proto field, message, or capability bit changes.
- No ODBC behavior, SQLSTATE, baseline, capture, or conformance mock change.
- No new dependency; no change to `Cargo.toml`/`Cargo.lock`.
- No change to the live-session cap semantics, session lifecycle, or
  `BoundServer::local_addr`/`live_connections`/`serve_blocking`.
- No change to `docs/archive/deferred.md` or `docs/audits/memory/agreed-findings.md` other
  than the M14 status update by the coder.
- No `.claude/` writes.

## Target contract

- The listener tracks concurrent pre-auth connections with cap
  `max_connections`; `0` means unlimited.
- After accepting a TCP connection and applying TCP keepalive, the accept loop
  reserves a pre-auth slot before spawning `serve_connection`.
- When the cap is reached, the accepted stream is dropped immediately and the
  loop continues accepting; no task is spawned and no session is created.
- A connection is pre-auth from accept until its first authorized call is
  handled or it closes.
- The pre-auth reservation is released exactly once: on the first authorized
  call handled (after `authorize` succeeds, at `ensure_session`), or on
  connection close (channel close, idle timeout, shutdown, cleanup).
- An authorized call refused by the live-session cap (`ResourceExhausted`)
  still releases the connection's pre-auth slot.
- Unauthenticated calls do not release the slot.
- Existing live-session cap behavior is unchanged: over-cap authorized calls
  return `ResourceExhausted` and the connection stays open until idle timeout
  or close; `max_connections = 0` is unlimited for live sessions and pre-auth
  connections.
- Idle-close behavior is unchanged: `idle_timeout` closes a pre-auth
  connection and its slot is released.
- No public API change, no new dependency, no wire/proto change, no ODBC
  behavior change. The implementation may place the pre-auth counter in
  `server.rs` or `session.rs`; its name and structure are not pinned.

## Required coder unit tests

The coder writes unit tests in `crates/flex-odbc-server/src/tests.rs` covering
the same four behaviors with the internal `test_support` helpers
(`try_connect`, `wait_live`, `with_server`, plus the existing `config`,
`Factory`, `call_bounded`, and `hello` helpers):

- **Pre-auth cap.** `max_connections = 1`, `idle_timeout = ZERO`: first TLS
  connection succeeds; a second concurrent unauthenticated connection is
  refused at connect (`try_connect` returns `Err`); dropping the first frees
  the slot so a later connection succeeds within `WAIT`.
- **First authorized call releases the slot.** `max_connections = 1`: client A
  connects and `hello` succeeds (`wait_live` 1); client B connects and `hello`
  returns `ResourceExhausted`; client C still connects.
- **Zero is unlimited.** `max_connections = 0`: several concurrent
  unauthenticated TLS connections all succeed.
- **Idle close frees the slot.** `max_connections = 1`,
  `idle_timeout = 100ms`: first connection succeeds; after the idle close a
  new connection succeeds.

Existing server tests (`max_connections_caps_live_sessions`,
`zero_max_connections_is_unlimited`, and the rest of the suite) must stay
green unchanged.

The behavioral fixture in `test-harness/tests/server_preauth_cap.rs` is the
red fixture; the coder's unit tests are the in-crate behavior oracle.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -q -p flex-odbc-server -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test server_preauth_cap -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The existing unit, ABI, SDK conformance, and golden suites
in `gate.ps1` are the behavior regression oracle and must stay green.

## Test contract

`test-harness/tests/server_preauth_cap.rs` is the executable form of this
spec. It uses `GrpcServer`, `StubFactory::ok()`, `server_config`, `Pki`, and
`WAIT` from `test-harness/src/grpc_conformance.rs`, adds no dependencies, and
fails on the current tree because the second pre-auth connection is accepted
instead of refused at accept.

| Test | Assertion |
| --- | --- |
| `pre_auth_connections_are_capped_at_max_connections` | `max_connections = 1`, `idle_timeout = ZERO`: first TLS connection succeeds; a second concurrent unauthenticated TLS connection returns `Err` from connect; dropping the first frees the slot so a later connection succeeds within `WAIT` (red assertion) |
| `authenticated_connection_releases_pre_auth_slot` | `max_connections = 1`: client A's `hello` succeeds (`live = 1`); client B connects and its `hello` returns `ResourceExhausted`; client C still connects because B's first authorized call released its pre-auth slot |
| `zero_max_connections_allows_unlimited_pre_auth_connections` | `max_connections = 0`: four concurrent unauthenticated TLS connections all succeed |
| `idle_timeout_closes_pre_auth_connection_and_frees_slot` | `max_connections = 1`, `idle_timeout = 100ms`: first connection succeeds; after the idle close a new connection succeeds within `WAIT` |

All waits are bounded by `WAIT`. The test does not pin counter placement,
helper names, or the accept-loop structure.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing server tests and the full
  suite in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `pre_auth_connections_are_capped_at_max_connections` | host-only tooling | red: the second pre-auth connection is accepted (no listener cap) | **green** |
| `authenticated_connection_releases_pre_auth_slot` | host-only tooling | green (current tree has no pre-auth cap); guards that the cap does not strand a slot after an authorized call | **green** |
| `zero_max_connections_allows_unlimited_pre_auth_connections` | host-only tooling | green; guards `0` = unlimited for pre-auth | **green** |
| `idle_timeout_closes_pre_auth_connection_and_frees_slot` | host-only tooling | green; guards idle close releases the pre-auth slot | **green** |

## Conflicts / pending

- None. The M14 fix is a behavior-preserving refactor with no reference
  conflict and no capture dependency.
- The behavioral fixture proves the listener cap and release points from
  outside; the coder's unit tests add the in-crate assertions using
  `test_support`.
