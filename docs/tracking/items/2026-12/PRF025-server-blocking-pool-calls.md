---
id: PRF025-server-blocking-pool-calls
kind: issue
state: resolved
status_text: resolved (2026-12-31, measured; no change, PR #1184)
title: The server runs every call on the blocking pool.
date: 2026-12-27
track: performance
priority: low
effort: M
rationale: The server runs every call on the blocking pool.
evidence: `crates/flex-odbc-server/src/service.rs`
action: run synchronous handlers on the async worker or use a dedicated worker pool; needs a server-side measurement first.
source: docs/performance/agreed-findings.md
plan: PT-15, PT-24
updated: 2026-12-31
---

- **Category:** handles, locks, and runtime. **Owning area:**
  `crates/flex-odbc-server/src/service.rs`.
- **Source:** Grok review reconciliation (2026-12-27), Grok Minor 9.
- **Measurement:** unmeasured / operator-run; server-side time is out of scope
  for the host benchmark (U-5).
- **Code evidence:** `tokio::task::spawn_blocking`
  (`crates/flex-odbc-server/src/service.rs:175`) plus a oneshot channel per
  call (`:168`).
- **Problem:** every sidecar call pays a blocking-pool dispatch and a oneshot
  channel.
- **Smallest fix:** run synchronous handlers on the async worker or use a
  dedicated worker pool; needs a server-side measurement first.
- **Expected effect:** unknown until measured; server-side.
- **Acceptance metric:** a server-side benchmark or a same-tag A/B on
  `mock.execute`; no wire change.
- **One-PR scope:** `crates/flex-odbc-server/src/service.rs`.
- **Constraint:** the one-data-request-in-flight slot and cancel ordering
  (ADR 0002 §1/§3); no wire change.
- **Decision (2026-12-27):** open enhancement finding. `SessionHandler::call`
  is synchronous (`crates/flex-odbc-server/src/session.rs:45-51`), so
  `spawn_blocking` keeps the async runtime free; running handlers on the async
  worker would block it, and a dedicated worker pool is not a low-effort
  change. Server-side effect is unmeasured (U-5). **Status:** open —
  enhancement finding.
- PR: #1184
- Resolved (2026-12-31, task P25): measured with
  `cargo test -p flex-odbc-server --lib p25_measures_blocking_pool_dispatch_cost -- --nocapture --test-threads=1`
  (debug, 2000 iterations, median of three runs): dispatch p50 5,500 ns /
  p95 35,000 ns, handler-only p50 300 ns, bare `spawn_blocking` p50 2,300 ns
  / p95 13,800 ns. Dispatch p50 is ~0.7% of `mock.execute` (release p50
  817,500 ns, debug audit p50 808,200 ns). No change: keep `spawn_blocking`
  so the synchronous `SessionHandler::call` stays off the async worker; a
  dedicated worker pool would still pay the ~2.3 µs thread wake and channel
  round-trip and is not justified.
