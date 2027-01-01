---
id: MEM013-accept-loop-joinset-retention
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-m13-server-joinset, PR #1014)
title: The server accept loop's `JoinSet` keeps finished connection tasks until shutdown because `join_next` runs only after the accept loop ends.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: The server accept loop's `JoinSet` keeps finished connection tasks until shutdown because `join_next` runs only after the accept loop ends.
evidence: `crates/flex-odbc-server/src/server.rs`
action: Reap finished tasks in the accept loop with a non-blocking `try_join_next` or a periodic `join_next`. One file.
source: docs/memory/agreed-findings.md
plan: PT-11, PT-25
updated: 2026-12-28
---

**Provenance.** Grok review reconciliation (2026-12-27), Grok Minor 4 ("The
server accept loop keeps finished connection tasks").

**Evidence (retention edge).** `Server::serve` creates `let mut tasks =
JoinSet::new()` (`crates/flex-odbc-server/src/server.rs:127`), spawns each
connection into it (`:145`), and calls `join_next` only after the accept loop
ends (`:162`). Tokio's `JoinSet` keeps a finished task until it is joined, so
each closed connection leaves an entry until shutdown.

**Release edges.** Entries drop when `join_next` drains the set at shutdown.

**Proof status.** `code-path` — the spawn and single join site are read from
code.

**Problem.** A long-running server retains one small task entry per closed
connection until it stops.

**Smallest fix (one PR).** Reap finished tasks in the accept loop with a
non-blocking `try_join_next` or a periodic `join_next`. One file.

**Scope.** One reviewable PR. **Status:** open.
- Resolved (2026-12-28, task refactor-m13-server-joinset, PR #1014): reaped finished connection tasks in the server accept loop.
