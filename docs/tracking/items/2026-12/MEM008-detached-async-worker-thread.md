---
id: MEM008-detached-async-worker-thread
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-m8-async-worker-pin, PR #1041)
title: The async worker thread is detached, never joined, and not module-pinned; it holds `Arc<Statement>` after the handle is freed.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: The async worker thread is detached, never joined, and not module-pinned; it holds `Arc<Statement>` after the handle is freed.
evidence: `odbc/async_exec.rs`, `platform/windows.rs`
action: Pin the module before spawning the worker (add a `PinSite` variant and call `platform::pin_module`), matching the other long-lived threads. One file plus the `PinSite` enum.
source: docs/memory/agreed-findings.md
plan: PT-25
updated: 2026-12-28
---

**Evidence (lifetime edge).** `start_worker` spawns a `flex-odbc-async` thread
and drops the `JoinHandle` (`sdk/src/odbc/async_exec.rs:107-124`); the worker
holds `Arc<Statement>` (`:107`) and calls `finish_async` (`:123`). No
`pin_module` call exists in `async_exec.rs`; the module is pinned only for
Transport (`sdk/src/ipc/grpc.rs:185`), Launcher
(`sdk/src/launcher.rs:720,1245`), and Presenter
(`sdk/src/platform/windows.rs:774`). The worker is not joined on
`SQLFreeHandle(ENV)`, `SQLDisconnect`, or statement free.

**Release edges.** The worker ends when its body returns, bounded by the
request deadline/backstop; the `Arc<Statement>` (and through it the
connection/environment) drops then. No join or pin on any free path.

**Proof status.** `code-path` — the spawn edge, the dropped handle, and the
missing pin are read from code.

**Problem.** An in-flight async operation keeps the statement (and its
buffered page) alive after the handle is freed, and the detached thread can
outlive a module unload because it is not pinned.

**Smallest fix (one PR).** Pin the module before spawning the worker (add a
`PinSite` variant and call `platform::pin_module`), matching the other
long-lived threads. One file plus the `PinSite` enum.

**Scope.** One reviewable PR. **Status:** open.

- Task: refactor-m8-async-worker-pin
- Resolved (2026-12-28, task refactor-m8-async-worker-pin, PR #1041):
  `start_worker` pins the module with `PinSite::AsyncWorker` before spawning
  the worker; see `docs/memory/agreed-findings.md` M8.
