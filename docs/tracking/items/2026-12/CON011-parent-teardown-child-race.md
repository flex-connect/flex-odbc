---
id: CON011-parent-teardown-child-race
kind: grooming
state: resolved
status_text: resolved (2026-12-29, task CON011-parent-teardown-child-race, PR #1088)
title: parent teardown child-check/remove window is not locally atomic
date: 2026-12-27
track: concurrency
priority: medium
effort: M
rationale: parent teardown child-check/remove window is not locally atomic
evidence: `docs/deferred/archive/2026-12.md:4591-4595` ("Parent teardown is not locally atomic"); `handles/registry.rs:292-386` child-check/remove window unchanged.
action: make the parent teardown child-check/remove atomic; tracked by CON012-the-rust-c-and-java-csv-backends-remain
source: docs/ffi/agreed-findings.md
plan: PT-19
updated: 2026-12-31
---

- Evidence: `docs/deferred/archive/2026-12.md:4591-4595` ("Parent teardown is not locally atomic"); `handles/registry.rs:292-386` child-check/remove window unchanged.
- Status: still open
- PR: #1088
- Resolved (2026-12-29, task CON011-parent-teardown-child-race): parent-child links live in the handle
  registry under the handle-table lock, so parent teardown checks children and
  removes the parent in one critical section and child allocation checks parent
  liveness and inserts the child plus its parent link in one critical section;
  the FFI window is closed (`free_handle_impl` calls `handles::free` first and
  releases/dissolves only on `SQL_SUCCESS`) and `SQLDisconnect` teardown is
  atomic (registry children removed and a closed DBC mark set under the write
  lock, rejecting child allocation until the connection is reopened); unit
  tests cover parent-link cleanup, HY010 diagnostics, concurrent ENV/DBC
  alloc/free atomicity, the disconnect-vs-alloc race, and concurrent
  double-free.
