---
id: DP002-connection-lifecycle-state
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp2-connection-state, PR #1023)
title: `Connection` lifecycle is split across four atomics, two mutexes, and `ConnectCancel`; no connection state enum
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: `Connection` lifecycle is split across four atomics, two mutexes, and `ConnectCancel`; no connection state enum
evidence: `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/connect.rs`
action: Introduce a `ConnectionState` enum behind one `Mutex` (or a single `ConnectionLifecycle` struct) with the connect/browse/disconnect transitions as methods; keep atomics only for lock-free reads if needed.
source: docs/design-patterns/agreed-findings.md
plan: PT-22
updated: 2026-12-28
---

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
  statement, not the connection. Adjacent to architecture DP021-statement-lifecycle-state-machine (statement
  lifecycle) but a distinct object; DP021-statement-lifecycle-state-machine does not own it.
- **Smallest proposed fix.** Introduce a `ConnectionState` enum behind one
  `Mutex` (or a single `ConnectionLifecycle` struct) with the
  connect/browse/disconnect transitions as methods; keep atomics only for
  lock-free reads if needed.
- **Scope.** One reviewable PR.
- **Status.** open.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 L12 (matched in
  substance; Grok rated it a Minor readability nit on `connected`,
  `ever_connected`, and `browse_active`). This ledger keeps Medium because the
  split also covers `refresh`, `session`, and `ConnectCancel` and the connect
  ordering window.
- Resolved (2026-12-28, task refactor-dp2-connection-state, PR #1023): introduced the `ConnectionState` enum behind one lock.
