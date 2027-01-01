---
id: ARC044-odbc-async-adr-0002-amendment
kind: def
state: resolved
status_text: resolved (2026-12-24, task sql-attr-metadata-id-async-adr-closeout, PR #962)
title: ADR 0002 §8 says asynchronous execution is out of scope; Phase 5 implements statement-level polling
date: 2026-12-23
track: architecture
order: 13
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLSetStmtAttr/SQLGetStmtAttr/SQLSetConnectAttr/SQLGetConnectAttr (SQL_ATTR_ASYNC_ENABLE), SQLGetInfo (SQL_ASYNC_MODE), SQLCompleteAsync, SQLCancel/SQLCancelHandle
- Task: sql-attr-max-length + async execution (Phase 5 merged slice)
- Found by: task-tester, while writing the phase-5 `SQL_ATTR_MAX_LENGTH` and async execution fixture.
- Observed: ADR 0002 §8 ("Asynchronous execution is out of scope") predates the Phase 5 design. The Phase 5 merged slice implements statement-level asynchronous execution (`SQL_ASYNC_MODE = SQL_AM_STATEMENT`) host-locally: with effective `SQL_ATTR_ASYNC_ENABLE` ON, the wire-reaching statement operations (`SQLExecDirect`/`W`, `SQLPrepare`/`W`, `SQLExecute`, wire `SQLMoreResults`, the ten catalog functions and `W` forms, page-request `SQLFetch`/`SQLFetchScroll`, and `SQLDescribeParam`) run their existing sidecar request on a host worker thread and return `SQL_STILL_EXECUTING` (2); the worker takes the existing per-environment single data round-trip slot (ADR 0002 serialization preserved), publishes an in-flight record, and completes through polling with the original function (arguments ignored after handle check) or `SQLCompleteAsync`; `SQLCancel`/`SQLCancelHandle` remain out of band and cancel the worker's request (the completed operation reports `HY008`); there is no server streaming and no wire protocol change. Host-local functions, `SQLSetPos` wire operations, `SQLBulkOperations`, and `SQLParamData` stay synchronous in this slice.
- Expected: the ADR process requires a new ADR/grill amendment for the async design; this task's scope is the fixture and spec, not changing ADR 0002. ADR 0002 §8 still states asynchronous execution is out of scope, so the codebase and ADR differ until the amendment lands.
- Needed: amend ADR 0002 §8 through the ADR/grill process to record the host-local polling design (worker + single data round-trip slot + in-flight record + out-of-band cancel + `SQLCompleteAsync` + per-connection `HY010` gate) and remove the out-of-scope statement, or overturn the design. No driver behavior, fixture, or replay baseline is blocked on the amendment. Documented in `docs/test-specs/phase-5/sql-attributes.md` ("Asynchronous execution semantics").
- PR: #962
- Resolved (2026-12-24, sql-attr-metadata-id-async-adr-closeout): ADR 0002 §8 was amended (2026-12-24) to record the host-local polling design, with the grill notes in `docs/adr/grill-notes/0002-ipc-concurrency-cancellation-grill-notes.md`. The spec's "Asynchronous execution semantics" and replay plan now point to the amended ADR; the existing async scenarios/tests are unchanged and `.\scripts\check-adr-grill.ps1 -BaselineRef origin/main` validates the amendment.
