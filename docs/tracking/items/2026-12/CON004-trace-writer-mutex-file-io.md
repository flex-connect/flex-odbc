---
id: CON004-trace-writer-mutex-file-io
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-t4-trace-writer-io, PR #1050)
title: `trace::WRITER_MUTEX` held across file I/O
date: 2026-12-27
track: concurrency
priority: low
effort: M
rationale: `trace::WRITER_MUTEX` held across file I/O
evidence: `sdk/src/trace.rs`
action: Move the file I/O to a dedicated trace writer thread with a bounded queue; callers enqueue the bounded line non-blocking.
source: docs/concurrency/agreed-findings.md
plan: PT-29
updated: 2026-12-31
---

- **Evidence.** `sdk/src/trace.rs:360,378-396`.
- **Interleaving.** With tracing enabled, every traced call takes the
  process-global `WRITER_MUTEX` at `trace.rs:378` and holds it across
  `std::fs::metadata`, `remove_file`, `rename`, `OpenOptions::open`, and
  `write_all` (`:379-396`). A slow or blocked trace file (network share,
  antivirus, full disk) blocks every traced call's return, including
  `SQLCancel` (the cancel body runs before `write_call_line`, but the thread
  cannot return or issue further calls).
- **Consequence.** Head-of-line blocking of all traced ODBC calls on trace-file
  I/O.
- **Problem.** A process-global mutex is held across blocking file I/O.
- **Smallest proposed fix.** Move the file I/O to a dedicated trace writer
  thread with a bounded queue; callers enqueue the bounded line non-blocking.
- **Scope.** One reviewable PR (`sdk/src/trace.rs`).
- **Status.** open.

- PR: #1050
- Resolved (2026-12-28, task refactor-t4-trace-writer-io): trace file I/O moved to a dedicated writer thread with a bounded non-blocking queue.

- Task: T4
