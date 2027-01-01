---
id: DEF-2026-12-29-q3-queued-cancel-observable-race
kind: def
state: resolved
status_text: resolved (2026-12-31, task DEF-2026-12-29-q3-queued-cancel-observable-race, PR #1189)
title: Q3 queued-cancel tests poll state set before the queued marker is registered
date: 2026-12-29
track: cross-cutting
order: 2
priority: low
effort: S
rationale: The executing flag and cleared diagnostic are set before `session.enqueue`, so a preempted worker lets `SQLCancel` return `NoOperation` and the queued call proceeds; closing the window needs a host-side post-enqueue observable or setting the state after enqueue.
evidence: `test-harness/tests/ipc_deadline.rs:95`, `test-harness/tests/statement_get_type_info.rs:292`, `sdk/src/odbc/ffi/statement/exec.rs:492`, `sdk/src/odbc/ffi/statement/catalog.rs:31`, `sdk/src/sidecar.rs:473`
action: In a host change, set the executing/preparing state after `session.enqueue` or expose a queued observable; then replace the pre-enqueue polls in the two Q3 tests.
summary: The Q3 queued-cancel tests poll the executing flag or a cleared diagnostic, both set before `session.enqueue`; a preempted worker lets `SQLCancel` return `NoOperation` and the queued call proceeds. Closing the window needs a host-side post-enqueue observable or setting the state after enqueue.
source: docs/testing/agreed-findings.md
updated: 2027-01-01
---

- Function: test-harness
- Found by: task-reviewer, while reviewing Q3 (`feat/q3-test-sleep-sync`).
- Observed: `wait_for_executing` (`test-harness/tests/ipc_deadline.rs:95`) polls `SQLGetStmtAttr` for `HY010`, and `wait_for_catalog_call_start` (`test-harness/tests/statement_get_type_info.rs:292`) polls for the planted `HY024` diagnostic to clear. The executing flag (`sdk/src/odbc/ffi/statement/exec.rs:492`) and the diagnostic clear (`sdk/src/odbc/ffi/statement/catalog.rs:31`) are set before `session.enqueue` (`sdk/src/sidecar.rs:473`), so a worker preempted between the two lets `SQLCancel` return `NoOperation` and the queued call proceeds instead of returning `HY008`.
- Expected: the queued-cancel tests should not depend on a pre-enqueue observable; the cancel must reach the queued marker.
- Needed: in a host change, set the executing/preparing state after `session.enqueue` or expose a queued observable; then replace the pre-enqueue polls in the two Q3 tests. Q3 is test-only, so this is deferred.
- PR: #1189
- Resolved (2026-12-31, task DEF-2026-12-29-q3-queued-cancel-observable-race): deferred in-flight guards activate after `session.enqueue_queued` and before the slot wait; the two Q3 tests poll the post-enqueue `HY010` state.
