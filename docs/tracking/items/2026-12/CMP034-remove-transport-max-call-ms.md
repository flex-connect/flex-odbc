---
id: CMP034-remove-transport-max-call-ms
kind: issue
state: resolved
status_text: resolved (2026-12-30, owner direction)
title: Remove the TransportMaxCallMs backstop; the ODBC attribute is the only deadline
date: 2026-12-30
track: compliance
source: operator note
updated: 2026-12-30
---

- Function: compliance
- Found by: owner, while reviewing the 300 s transport backstop and the
  `SQL_ATTR_QUERY_TIMEOUT` default of `0`.
- Observed: `TransportMaxCallMs` (default 300000 ms, `0` does not disable it)
  bounded every call whose ODBC deadline was absent or `0`, and the Rust server
  SDK defaulted `ServerConfig::call_timeout` to 300 seconds. A query with
  `SQL_ATTR_QUERY_TIMEOUT = 0` was cut off after five minutes with `HYT00`, and
  a query with an explicit timeout above 300 seconds was cut off by the server
  before its own deadline. The reference defines `0` as "no timeout".
- Expected: the ODBC attribute is the only host deadline; a `0` attribute waits
  without a host deadline; keepalive detects a dead peer; the server
  `call_timeout` default is zero (disabled); a stale `TransportMaxCallMs` value
  is ignored and removed by the installer and registration scripts.
- Needed: remove `TransportMaxCallMs` from the host config, plan, session, and
  installer; make `CallDeadline.at` optional; set `DEFAULT_CALL_TIMEOUT` to
  `Duration::ZERO`; update the tests, rules, and docs; record ADR 0044.
- Resolved (2026-12-30, owner direction): `TransportMaxCallMs` is removed from
  `sdk/src/config.rs`, `sdk/src/transport.rs`, `sdk/src/session.rs`,
  `sdk/src/odbc/handles/env.rs`, the installer, and the registration scripts;
  `CallDeadline.at` is `Option<Instant>` and `None` waits without a deadline;
  the reopen handshake and connection restore run under the caller's ODBC
  deadline (only the initial environment handshake, `set_env_attr` at
  `SQLSetEnvAttr`, `alloc_connect` at `SQLAllocHandle(DBC)`, and `free_env`
  keep the 30 s constant); `DEFAULT_CALL_TIMEOUT` is `Duration::ZERO`; the two `transport_runtime.rs`
  tests assert a stale `TransportMaxCallMs=500` does not cut off a `0` timeout;
  ADR 0044 amends ADR 0007 decision 7 and ADR 0025 decision 3.
