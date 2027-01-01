# Server idle policy: a connected session counts as activity (Phase 7)

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, and no `REQUIRED_SCENARIOS`
change. The normative sources are:

- ADR 0021 decision 7, "A connected session counts as server activity"
  (`docs/adr/0021-sidecar-launch.md`).
- `docs/developer/grpc-deployment.md`, "The server SDK's idle policy".
- `docs/test-specs/phase-7/grpc-server-sdks-csharp-java.md` §2 (listener and
  per-channel session).

## Behavior rule

The server closes an idle channel only when **no call is in flight and no
connection under that channel's session is connected**. A connected session
counts as activity. A zero idle timeout still disables the close; the 64 MiB
message bound, TLS/token authentication, and exactly-once session cleanup are
unchanged. A connection counts as connected only between a successful `connect`
and its `disconnect` or `free_connect`; an allocated but never-connected
connection does not count.

Observable behavior per language:

| Language | A connected session stays live | After the last disconnect |
|---|---|---|
| Rust server SDK | `BoundServer::live_connections() == 1`; the handler's `close()` has not run | `live_connections() == 0`; `close()` ran exactly once |
| C# sample | `GrpcBoundServer.LiveConnections == 1`; the factory's close count is 0 | `LiveConnections == 0`; close count is 1 |
| Java sample | `BoundServer.liveConnections() == 1`; the close count is 0 | `liveConnections() == 0`; close count is 1; a later call is `UNAVAILABLE` |

## API contract

### Rust server SDK (`crates/flex-odbc-server`)

- `SessionHandler` gains `fn connected_count(&self) -> usize` with a default
  body returning `0`, so existing handlers keep compiling unchanged.
- `SessionSlot` gains an `AtomicUsize` cache. `run_call` refreshes it from
  `session.connected_count()` while it still holds the handler guard (after
  `call_with_cancel` returns, before the guard is released). The idle watcher
  reads the cache and must never lock the handler, so it never blocks behind an
  in-flight call.
- `SessionSlot::connected_count()` reads the cached atomic.
- `idle_watch` treats `slot.in_flight_count() > 0 || slot.connected_count() > 0`
  as not idle: it re-checks after the existing 10 ms interval, and closes only
  when both are zero and `time_since_activity() >= timeout`.
- `CsvSession` (`samples/rust-sample/src/grpc.rs`) implements
  `connected_count` by delegating to a new `CsvBackend::connected_count()`;
  `CsvBackend` (`samples/rust-sample/src/backend/csv_backend.rs`) counts the
  `connections` entries whose value is `true`.

### C# sample (`samples/csharp-sample`)

- `ISessionHandler` gains `int ConnectedCount => 0;` (a default interface
  member).
- `SessionSlot` caches it in a volatile `int` after each `RunCall` while it
  holds `handlerGate` (after `session.Call` returns, before the gate is
  released). `WatchIdle` treats `InFlightCount > 0 || ConnectedCount > 0` as
  not idle and re-checks after 10 ms.
- `RouterSession` implements `ConnectedCount => backend.ConnectedCount`;
  `ISidecarBackend` gains `int ConnectedCount => 0;`, and `CsvBackend` returns
  the number of `connections` values that are `true`.
- The test-only `CountingSession` wrapper in `GrpcServerTests.cs` must forward
  `ConnectedCount` to its inner session, or the cached count stays 0.

### Java sample (`samples/java-sample`)

- `SessionHandler` gains `default int connectedCount() { return 0; }`.
- `SessionSlot` caches it in a volatile `int` after each `runCall` (after
  `session.call` returns, before `gate.unlock()`).
- Remove `NettyServerBuilder.maxConnectionIdle`. Add a per-session idle
  watcher: a `ScheduledExecutorService` owned by `GrpcServer` (daemon threads,
  shut down in `BoundServer.stop()`), scheduled in
  `SessionTransportFilter.transportReady` when `idleTimeoutMs > 0` at a short
  re-check interval, and cancelled in `transportTerminated`. On each tick it
  skips while `inFlightCount() > 0 || connectedCount() > 0`; when both are zero
  and `timeSinceActivityMillis() >= idleTimeoutMs` it removes the session from
  the registry, calls `closeOnce()`, and stops the watcher.
- `RouterSession` implements `connectedCount()` by delegating to a new
  `SidecarBackend.connectedCount()` (`default int connectedCount() { return 0; }`);
  `WireBackend` counts the `connections` entries whose value is `TRUE`. The
  test-only `RouterSessionFactory` anonymous handler forwards
  `connectedCount()`.
- **Mechanism and rationale (grpc-java).** grpc-java exposes no public
  per-transport close: `ServerTransportFilter` cannot close a transport,
  `Server.shutdownNow()` closes every transport, and the per-transport
  `ServerTransport.shutdownNow()` is internal. The watcher therefore closes the
  application session and removes it from the registry rather than closing the
  TCP transport. `SidecarInterceptor` answers a call whose session id is absent
  with `Status.UNAVAILABLE` ("the sidecar session is closed") instead of
  `FAILED_PRECONDITION`, so the host maps it to a closed channel and reopens on
  the next call. A session closed by a `free_env` reply keeps its registry entry
  until the channel ends and still answers `FAILED_PRECONDITION`, preserving the
  §2 contract.

## Test plan

One test per language, plus the updated quiet-session test.

### Rust (`crates/flex-odbc-server/src/tests.rs`)

- `idle_channel_is_closed_and_cleaned_up` (updated): (1) a quiet channel with
  only `hello` is idle-closed and `close()` runs once; (2) an in-flight call is
  not idle-closed; (3) new block: a channel with `alloc_connect` and no
  `connect` is idle-closed and `close()` runs once (allocated is not
  connected).
- `connected_session_is_not_idle_closed` (new): `hello`, `alloc_connect`,
  `connect`; wait four idle timeouts; assert `live_connections() == 1` and
  `closes == 0`; then `disconnect` and assert `live_connections() == 0` and
  `closes == 1`. A second block repeats with `free_connect`.
- Test-only support: `TestSession` gains a `connected` counter that increments
  on `Connect` and decrements (saturating) on `Disconnect`/`FreeConnect`, and
  implements `connected_count`; request helpers `alloc_connect`, `disconnect`,
  `free_connect` are added.

### C# (`samples/csharp-sample/test/Server/GrpcServerTests.cs`)

- `IdleChannelIsClosedAndCleanedUpOnce` (updated): the quiet-session assertion
  is unchanged (creates 1, closes 1).
- `ConnectedChannelIsNotIdleClosed` (new): `RouterSessionFactory` over
  `FixtureData.Backend()`; `hello`, `AllocConnect`, `Connect(1, "csv")`; delay
  four idle timeouts; assert `bound.LiveConnections == 1` and
  `factory.Closes == 0`; `Disconnect(1)`; wait for `LiveConnections == 0`;
  assert `factory.Closes == 1`.
- `GrpcTestSupport` gains request builders `AllocConnect`, `Connect`,
  `Disconnect`, `FreeConnect`.

### Java (`samples/java-sample/src/test/java/dev/flexconnect/odbc/server/GrpcServerTest.java`)

- `idleChannelIsClosedAndCleanedUpOnce` (updated): a quiet session is
  idle-closed and `closes == 1`; a call on the channel after the close throws
  `StatusRuntimeException` with code `UNAVAILABLE` and `closes` stays 1. Drop
  the "Netty rounds up to a whole second" comment; the session watcher fires at
  the configured timeout.
- `connectedChannelIsNotIdleClosed` (new): `RouterSessionFactory`; `hello`,
  `allocConnect`, `connect(1, "csv")`; sleep four idle timeouts; assert
  `bound.liveConnections() == 1` and `metrics.closes == 0`; `disconnect(1)`;
  wait for `liveConnections() == 0`; assert `closes == 1`.
- `GrpcTestSupport` gains request builders `allocConnect`, `connect`,
  `disconnect`, `freeConnect`.

## Expected outcomes

| Case | Action | Expected |
|---|---|---|
| Quiet session, no connection | `hello`, wait past the timeout | closed; `close()` once |
| Allocated but never connected | `hello`, `alloc_connect`, wait past the timeout | closed; `close()` once |
| In-flight call | block a call past the timeout | still live; not idle-closed |
| Connected session | `connect`, wait past the timeout | still live; `close()` not run |
| After `disconnect` | `disconnect`, wait past the timeout | closed; `close()` once |
| After `free_connect` | `free_connect`, wait past the timeout | closed; `close()` once |
| Java call after idle close | `hello` on the dead session | `UNAVAILABLE`; `close()` once |

## Replay plan

- No ODBC call is replayed: these are server-suite tests, not function
  baselines.
- `DriverApi` methods needed: none.
- Replay test location and scenario filter: none.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Assertions: `step_matches`: none.
- Commands: `cargo test -q -p flex-odbc-server -- --test-threads=1`;
  `dotnet test samples\csharp-sample\test\Sidecar.Tests.csproj`;
  `mvn -B -f samples\java-sample\pom.xml verify`.

## Conflicts / pending

None. This is a server lifecycle rule, not a driver entrypoint; no reference
or capture conflict exists.
