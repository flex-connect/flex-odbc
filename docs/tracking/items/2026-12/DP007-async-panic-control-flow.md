---
id: DP007-async-panic-control-flow
kind: issue
state: resolved
status_text: resolved (2026-12-28, task DP7, PR #1061)
title: Async execution uses panic unwinding as control flow and runs the entry body twice
date: 2026-12-27
track: design-patterns
priority: high
effort: L
rationale: Async execution uses panic unwinding as control flow and runs the entry body twice
evidence: `sdk/src/odbc/async_exec.rs`, `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/ffi/statement/exec.rs`
action: is hidden in the transport send path (`env.rs`): a new request helper that forgets `probe_check` runs synchronously, and a helper called for a non-async reason during a probe unwinds by mistake. Unwinding runs `Drop` code and interacts with the FFI `catch_unwind` firewall. Polling depends on a thread-local function name set by the trace wrapper (`ffi/trace.rs:92`) and compared as a string with `async_op.tag` (`async_exec.rs:226-227`, `handles/statement.rs:906`).
source: docs/design-patterns/agreed-findings.md
plan: PT-05
updated: 2026-12-31
---

- **Evidence.** `sdk/src/odbc/async_exec.rs:75-77` (`probe_check` calls
  `resume_unwind(Box::new(AsyncProbe))`), `:145-164` (`run_async_capable` sets
  a thread-local `PROBE`, runs `catch_unwind(&body)`, and on `AsyncProbe`
  calls `start_worker`, which runs `body` again), `sdk/src/odbc/handles/env.rs:954,1001,1079`
  (`probe_check()` at the start of `request_on`, `request`, and
  `request_with_refresh_on`), `sdk/src/odbc/ffi/statement/exec.rs:752,848,1026,1123,1346,2360,2883`
  (`run_async_capable` wrappers for `SQLExecDirect(W)`, `SQLPrepare(W)`,
  `SQLExecute`, `SQLMoreResults`, and `SQLDescribeParam`). Contrast:
  `sdk/src/odbc/ffi/catalog.rs:404-407` starts the worker with owned filters
  and no probe.
- **Pattern / anti-pattern.** Exceptions as control flow; hidden re-execution;
  action at a distance.
- **Problem.** Every step the body takes before its first sidecar request runs
  twice: once in the probe, once in the worker. For `SQLExecDirect` that
  includes `clear_statement_diags`, parameter conversion, and
  `begin_exec_direct`, which resets execution state and closes the old cursor.
  Nothing enforces that these steps are repeatable, so a new non-repeatable
  step before the first request runs twice only when async is on. The async
  decision is hidden in the transport send path (`env.rs`): a new request
  helper that forgets `probe_check` runs synchronously, and a helper called
  for a non-async reason during a probe unwinds by mistake. Unwinding runs
  `Drop` code and interacts with the FFI `catch_unwind` firewall. Polling
  depends on a thread-local function name set by the trace wrapper
  (`ffi/trace.rs:92`) and compared as a string with `async_op.tag`
  (`async_exec.rs:226-227`, `handles/statement.rs:906`).
- **Smallest proposed fix.** Use the catalog pattern for all async-capable
  calls: split each entry into a synchronous prepare step (validate, read
  pointers into owned data, return a typed command) and a request step the
  worker runs; pass the function identity as an enum instead of
  `&'static str`.
- **Scope.** One reviewable PR (or one per entry family).
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 H1);
  re-verified at HEAD `45489c17`.
- PR: #1061
- Resolved (2026-12-28, task DP7, PR #1061): replaced the panic-unwinding async
  probe with a synchronous prepare step and a worker request step, and passed
  the entrypoint identity as an `EntryFunction` enum; the DP7 task merged in
  PR #1061 and this item was left open on main.
