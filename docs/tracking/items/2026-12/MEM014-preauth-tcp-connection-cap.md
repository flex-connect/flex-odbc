---
id: MEM014-preauth-tcp-connection-cap
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-m14-preauth-tcp-cap, PR #1016)
title: Pre-auth TCP connections are not capped by `max_connections`; the cap applies only when the first authorized call creates a session.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: Pre-auth TCP connections are not capped by `max_connections`; the cap applies only when the first authorized call creates a session.
evidence: `crates/flex-odbc-server/src/server.rs`, `session.rs`, `service.rs`
action: Cap concurrent accepted connections (or pre-auth tasks) at the listener, or check the cap before spawning. One file.
source: docs/memory/agreed-findings.md
plan: PT-11, PT-25
updated: 2026-12-28
---

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 5
("Connections before auth are not capped by `max_connections`"). Residual of
MEM025 (fixed).

**Evidence (allocation edge).** The accept loop spawns a task for every TCP
connection (`crates/flex-odbc-server/src/server.rs:133-151`) and creates a
lazy `SessionSlot` (`:144`). `max_connections` is checked only when the first
authorized call creates the session
(`crates/flex-odbc-server/src/session.rs:141-159`, `:244-245`); `authorize`
runs after tonic decodes the request body
(`crates/flex-odbc-server/src/service.rs:255`; decode limit
`server.rs:209-211`). Unauthenticated connections are closed by the idle
timeout (default 300 s, `config.rs:19`); stream (16) and per-connection
concurrency (8) limits bound each connection (`config.rs:26,29`).

**Release edges.** The connection task ends on idle timeout, shutdown, or
channel close; the lazy slot holds no session until auth.

**Proof status.** `code-path` — the accept/spawn path, the cap site, and the
auth-after-decode order are read from code.

**Problem.** A flood of pre-auth TCP connections can hold tasks and decoded
request bodies for up to the idle timeout without counting against
`max_connections`.

**Smallest fix (one PR).** Cap concurrent accepted connections (or pre-auth
tasks) at the listener, or check the cap before spawning. One file.

**Scope.** One reviewable PR. **Status:** open.
- Resolved (2026-12-28, task refactor-m14-preauth-tcp-cap, PR #1016): capped pre-auth connections at `max_connections`.
