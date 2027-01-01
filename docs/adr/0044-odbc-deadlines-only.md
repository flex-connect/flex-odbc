# 0044 — ODBC deadlines only: remove the transport backstop

- **Status:** Proposed (owner direction 2026-12-30)
- **Implementation:** implemented — `sdk/src/session.rs`, `crates/flex-odbc-server/src/config.rs`
- **Date:** 2026-12-30
- **Deciders:** project owner (direction, 2026-12-30), task architect (design)
- **Related:** ADR 0007 (gRPC transport; decision 7 amended here), ADR 0025
  (Windows installer; decision 3 amended here), ADR 0002 (per-environment
  serialization and cancellation), `sdk/src/session.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/config.rs`,
  `crates/flex-odbc-server/src/config.rs`, `docs/developer/sidecar-guide.md`
- **Amends:** ADR 0007 decision 7's transport-liveness backstop paragraph
  (`TransportMaxCallMs`) and the server `call_timeout` default of 300 seconds;
  ADR 0025 decision 3's installer value list (`TransportMaxCallMs`); ADR 0002's
  "host deadline as the backstop" wording (a `0` attribute has no host
  deadline).
- **Wire impact:** none. No proto field, capability bit, or `PROTOCOL_VERSION`
  change. The host stops attaching `grpc-timeout` for an unbounded call; the
  server already treats an absent header as unbounded.
- **Public API impact:** breaking. `DriverConfig::transport_max_call` and
  `ConfigError::InvalidMaxCall` are removed from the stable `api` surface; the
  `sdk-internals` constants `DEFAULT_TRANSPORT_MAX_CALL` and
  `REGISTRY_TRANSPORT_MAX_CALL` are removed too.
- **Grill:** required — [notes](grill-notes/0044-odbc-deadlines-only-grill-notes.md)

## Context

ODBC defines `SQL_ATTR_QUERY_TIMEOUT` (ODBC 1.0) as "the number of seconds to
wait for a SQL statement to execute before returning to the application. If
*ValuePtr* is equal to 0 (default), there is no timeout." `SQL_ATTR_LOGIN_TIMEOUT`
and `SQL_ATTR_CONNECTION_TIMEOUT` use the same `0` = no timeout convention.
There is no standard ODBC `SQL_ATTR_COMMAND_TIMEOUT` or `SQL_ATTR_CONNECT_TIMEOUT`.

The host added a transport-liveness backstop, `TransportMaxCallMs` (default
300000 ms, `0` does not disable it), that bounded every call whose ODBC
deadline was absent or `0`. The Rust server SDK also defaulted
`ServerConfig::call_timeout` to 300 seconds. Together they meant a query with
`SQL_ATTR_QUERY_TIMEOUT = 0` was cut off after five minutes with `HYT00`, and a
query with an explicit timeout above 300 seconds was cut off by the server
before its own deadline. That contradicts the reference's `0` = no timeout and
makes a long-running query fail without the application asking for a timeout.

The host already applies HTTP/2 keepalive (30 s ping interval, 10 s ping
timeout, pings while idle) and a 60 s TCP keepalive on every endpoint, and the
server SDK applies the same keepalive defaults. A dead or half-open peer is
detected by keepalive; when the governing ODBC timeout is `0` (no timeout), a
peer that stays connected but never answers is the application's responsibility
to cancel with `SQLCancel`/`SQLCancelHandle`. A non-zero attribute makes the
driver time out.

## Decision

### 1. The ODBC attribute is the only host deadline

Remove `TransportMaxCallMs` from the host: the registry value, the
`DriverConfig` field, the `GrpcClientPlan` field, the `Session` backstop, and
the `ConfigError::InvalidMaxCall` variant. A stale `TransportMaxCallMs` value
in the driver key is ignored, like other retired values.

`CallDeadline.at` becomes `Option<Instant>`. An ODBC attribute of `0` (or an
absent attribute) produces `at: None`; the slot wait, the reopen wait, the
response wait, the refresh/retry stages, and the cancel acknowledgement then
block until the reply, a cancel, or a transport failure. The driver's default
for `SQL_ATTR_LOGIN_TIMEOUT` is `0` (no timeout), a driver-defined choice the
reference permits. An explicit ODBC deadline still computes one absolute
instant at entry and keeps ADR 0007 §3's timeout mapping (`HYT00` for query and
login deadlines, `HYT01` for connection deadlines, `08001` on the establish
path); for `SQL_ATTR_CONNECTION_TIMEOUT` the reference's attribute text says
`HYT00` while the function-specific `HYT01` rows win (ADR 0036).

The reopen handshake and connection restore run under the caller's ODBC
deadline, so a `0` login timeout waits indefinitely for a reopen. Only the
initial environment handshake at `SQLAllocHandle(ENV)`, the `set_env_attr` at
`SQLSetEnvAttr`, the `alloc_connect` at `SQLAllocHandle(DBC)`, and the
`free_env` teardown keep the fixed 30-second host constant, because no DBC
attribute exists before the DBC is allocated.

`SQLDisconnect`'s notice is governed by `SQL_ATTR_CONNECTION_TIMEOUT`; with `0`
it waits until the sidecar replies or the transport fails.
`SQLCancelHandle(SQL_HANDLE_DBC)` does not cancel the disconnect notice;
`SQLFreeHandle(DBC)`'s teardown notice keeps the fixed 1 s `TEARDOWN_TIMEOUT`.

### 2. The server SDK default deadline is zero

`DEFAULT_CALL_TIMEOUT` becomes `Duration::ZERO` (disabled). An operator may
still set `ServerConfig::call_timeout` to a positive value; the server then
trips the call's `CancelToken` and answers `HYT00` in the envelope reply as
before. The server does not parse the incoming `grpc-timeout` header; tonic's
`GrpcTimeout` layer continues to enforce it. A hung handler holds the server's
data slot until it returns: `call_timeout` answers `HYT00` but does not free
the slot, so recovery is restarting the sidecar.

### 3. Keepalive is the liveness mechanism

The existing HTTP/2 and TCP keepalive settings stay unchanged on both host and
server. No new watchdog, heartbeat, or per-call backstop is added.

### 4. Installer and registration drop the value

The MSI no longer exposes `TRANSPORTMAXCALLMS` or writes `TransportMaxCallMs`;
the custom action no longer validates it. Both the installer and
`scripts/build-sdk.ps1 -Register` / `scripts/dev-bundle/register.ps1` remove a
stale `TransportMaxCallMs` value on install/registration.

### 5. Tests assert the new contract

The two `transport_runtime.rs` conformance tests hold a call with a stale
`TransportMaxCallMs=500` and `SQL_ATTR_QUERY_TIMEOUT=0` (or
`SQL_ATTR_LOGIN_TIMEOUT=0`), assert the call is still pending after 800 ms, then
release the stub and assert success. The session unit tests assert that a
`None` deadline waits for a delayed reply and that `call_deadline(None)` has
`at: None`. The server default pin asserts `DEFAULT_CALL_TIMEOUT == 0`. An
`env.rs` unit test shortens the 30 s handshake constant and asserts a reopen
with a `None` deadline waits past it; another asserts a bounded reopen reports
the caller's budget on expiry. `teardown_deadline.rs` already covers
`SQLDisconnect` with a positive `SQL_ATTR_CONNECTION_TIMEOUT` (`HYT01`) and the
fixed 1 s teardown deadline; the `0`-timeout unbounded cases are intentional
and not tested because they would hang by definition.

## Alternatives considered

- **Keep the 300 s host backstop.** Rejected: it contradicts the reference's
  `0` = no timeout and cuts off legitimate long queries. The application can
  set `SQL_ATTR_QUERY_TIMEOUT` or call `SQLCancel`.
- **Keep the 300 s server default.** Rejected for the same reason: it would
  still cut off a query whose ODBC timeout is `0` or above 300 seconds. An
  operator who wants a server-side cap can set `call_timeout`.
- **Use a shorter backstop for catalog calls only.** Rejected: catalog calls
  already take `SQL_ATTR_QUERY_TIMEOUT`; a separate hidden limit is a new
  design decision, not part of this change.
- **Rely on keepalive alone without removing the backstop.** Rejected: keepalive
  detects a dead peer, not a slow query; the backstop was the thing cutting off
  slow queries.

## Consequences and risks

- When the governing ODBC timeout is `0`, a sidecar that stays connected but
  never answers blocks the call until the application cancels it or the
  transport fails. `SQLCancel`/`SQLCancelHandle` remain the escape for a
  responsive sidecar; with a `0` timeout the cancel acknowledgement wait is
  also unbounded, and a dead peer is detected by keepalive (30 s ping interval,
  10 s ping timeout).
- `SQLDisconnect` with `SQL_ATTR_CONNECTION_TIMEOUT=0` waits for the disconnect
  notice; `SQLCancelHandle(SQL_HANDLE_DBC)` does not cancel it;
  `SQLFreeHandle(DBC)` uses the 1 s teardown deadline.
- A hung server handler holds the data slot; `call_timeout` bounds the client
  wait but does not free the slot; restart the sidecar to recover.
- A stale `TransportMaxCallMs` registry value is ignored silently, like other
  retired values; the installer and registration scripts remove it.
- The server SDK's `call_timeout` default changes from 300 s to disabled. A
  deployment that relied on the default cap must set `call_timeout` explicitly.
  `call_timeout` is the only operator cap and is per-server, not per-driver-key.
  Rollback is downgrading the DLL and installer; the removed registry value is
  not restored.
- Public API: `DriverConfig::transport_max_call` and
  `ConfigError::InvalidMaxCall` are removed from the stable `api` surface.
- The `transport_runtime.rs` tests now wait 800 ms per held call; the suite
  stays bounded by `WAIT`.
- No wire change: an unbounded call simply carries no `grpc-timeout` header.
