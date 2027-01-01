# ADR 0044 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-30. Scope: design and the accompanying code, docs, and tests.

## Method

Three independent read-only `adr-griller` reviewers, one per lens:
- reference — checked the ODBC reference pages for the timeout attributes, defaults, and SQLSTATEs.
- code-impact — checked the affected host, server, installer, scripts, tests, and docs.
- adversarial — attacked scope, compatibility, failure modes, and the amendment process.

One counter-round; the architect resolved every challenge.

## Outcome

17 challenges: 17 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | The 30 s handshake constant is justified as "no DBC attribute exists before a connection is allocated", but the reopen handshake runs with a DBC present and ignores the caller's login deadline, so `SQL_ATTR_LOGIN_TIMEOUT=0` is cut off at 30 s. | resolved — `Environment::reopen` now passes the caller's `Option<Instant>` deadline as `CallDeadline` to `run_handshake` and `restore_connections_on`; `None` waits without a deadline. The 30 s constant covers only the initial handshake, `alloc_connect` at `SQLAllocHandle(DBC)`, and `free_env`. New unit test `reopen_with_no_deadline_waits_past_the_handshake_constant`. | Decision 1, decision 5, sidecar-guide |
| G2 | reference | Context and Consequences say unconditionally that a never-answering peer is the application's responsibility to cancel, but a non-zero `SQL_ATTR_QUERY_TIMEOUT`/`SQL_ATTR_CONNECTION_TIMEOUT` makes the driver time out. | resolved — both sentences qualified with "when the governing ODBC timeout is `0` (no timeout)"; a non-zero attribute makes the driver time out. | Context, Consequences |
| G3 | reference | Decision 1 says an absent attribute produces `at: None`, but the reference makes the `SQL_ATTR_LOGIN_TIMEOUT` default driver-dependent. | resolved — Decision 1 states the driver's default is `0` (no timeout), a driver-defined choice the reference permits. | Decision 1 |
| G4 | reference | Decision 1 restates the timeout mapping without a citation, and the reference is ambiguous for `SQL_ATTR_CONNECTION_TIMEOUT` (`HYT00` in the attribute text, `HYT01` in the function rows). | resolved — Decision 1 cites ADR 0007 §3 and ADR 0036's resolution (function-specific `HYT01` rows win). | Decision 1 |
| G5 | code-impact | `SQLAllocHandle(DBC)` also uses the 30 s constant for `alloc_connect`, so the ADR's list of fixed-constant callers is incomplete. | resolved — Decision 1, the sidecar-guide deadline table, and the wire-protocol rule list `alloc_connect` at `SQLAllocHandle(DBC)`; no DBC attribute exists before the DBC is allocated. | Decision 1, sidecar-guide, wire-protocol rule |
| G6 | code-impact | ADR 0025 still lists `TRANSPORTMAXCALLMS` in the public-properties table and omits `TransportMaxCallMs` from the removal list. | resolved — the row is removed and `TransportMaxCallMs` is added to the removal list. | ADR 0025 |
| G7 | code-impact | `docs/developer/grpc-deployment.md` still lists `TRANSPORTMAXCALLMS` and omits it from the removal list. | resolved — the remote list drops it, notes it retired (ADR 0044), and the removal list names it. | grpc-deployment.md |
| G8 | code-impact | ADR 0002 still says "the host deadline remains the backstop" unconditionally; with a `0` attribute there is no host deadline, and ADR 0044 lists ADR 0002 as Related, not Amends. | resolved — ADR 0044's Amends line includes ADR 0002's wording; ADR 0002's header has "Amended by: 0044" and both sentences are qualified with "when the ODBC attribute sets one". | Header, ADR 0002 |
| G9 | code-impact | SEC010's resolved evidence cites the removed `DEFAULT_TRANSPORT_MAX_CALL` at `sdk/src/config.rs:49`. | resolved — `docs/security/agreed-findings.md` is the review-time record and is left as-is; the SEC010 tracking item's resolved bullet notes ADR 0044 removed the backstop and the deadline source is the ODBC attribute only. | SEC010 tracking item |
| G10 | adversarial | With `SQL_ATTR_QUERY_TIMEOUT=0` the target's in-flight deadline is `None`, so `SQLCancel`/`SQLCancelHandle` waits for the acknowledgement with no deadline and can block forever against a hung sidecar. | resolved — Consequences states the cancel acknowledgement wait is unbounded with a `0` timeout, keepalive detects a dead peer, and the unconditional "escape" claim is dropped. No fixed cancel timeout is added because it would be a non-ODBC host deadline. | Consequences |
| G11 | adversarial | `SQLDisconnect` in autocommit mode uses `SQL_ATTR_CONNECTION_TIMEOUT` (default `0`), the notice publishes no in-flight record so `SQLCancelHandle(SQL_HANDLE_DBC)` cannot cancel it, and `SQLFreeHandle(DBC)` uses the 1 s `TEARDOWN_TIMEOUT`. | resolved — Decision 1 and Consequences state the disconnect notice follows `SQL_ATTR_CONNECTION_TIMEOUT`, `0` is unbounded, `SQLCancelHandle(SQL_HANDLE_DBC)` does not cancel it, and `SQLFreeHandle(DBC)` uses the 1 s teardown deadline; sidecar-guide updated. | Decision 1, Consequences, sidecar-guide |
| G12 | adversarial | The server `call_timeout` does not release the data slot: the blocking task holds the slot guard until the handler returns, so a hung handler leaves the connection `HY010` after `HYT00`. | resolved — Decision 2 and Consequences state a hung handler holds the data slot, `call_timeout` answers `HYT00` without freeing it, and recovery is restarting the sidecar; sidecar-guide already said the slot stays busy. | Decision 2, Consequences |
| G13 | adversarial | "Wire impact: none" omits that the change removes public SDK API items (`DriverConfig::transport_max_call`, `ConfigError::InvalidMaxCall`, and the `sdk-internals` constants). | resolved — the header has a "Public API impact: breaking" bullet naming the stable `api` items and the `sdk-internals` constants; Consequences repeats it. | Header, Consequences |
| G14 | adversarial | Removing the host backstop and the installer value leaves no host-side operator cap and no rollback path; the server `call_timeout` is per-server, not per-driver-key. | resolved — Consequences states `call_timeout` is the only operator cap, per-server not per-driver-key, and rollback is downgrading the DLL and installer with the removed value not restored. | Consequences |
| G15 | adversarial | Decision 5 tests only the "still pending after 800 ms" case; there is no test for the cancel or disconnect path against a hung stub. | resolved — `teardown_deadline.rs` already covers `SQLDisconnect` with a positive `SQL_ATTR_CONNECTION_TIMEOUT` (`HYT01`) and the fixed 1 s teardown deadline; Decision 5 states the `0`-timeout unbounded cases are intentional and not tested because they would hang by definition. | Decision 5 |
| G16 | adversarial | The worktree rewrites accepted decision text in place in ADR 0007 and ADR 0025, while the ADR process says a changed decision is a new ADR that supersedes the old one. | resolved — the in-place amendment with a "Superseded by" pointer and an "Amended by" header is the established convention (ADR 0002 §7, ADR 0009); ADR 0044 carries both. | ADR 0007, ADR 0025 |
| G17 | adversarial | A stale `TransportMaxCallMs` is silently ignored with no warning, so a deployment that relied on the 300 s cap gets no signal. | resolved — intentional and consistent with other retired values (`TransportType`, `SidecarCommand`, `IpcMode`, `IpcTimeoutMs`); the installer and registration scripts remove it; Consequences says "ignored silently, like other retired values". | Consequences |
