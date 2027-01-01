---
id: FFI009-assert-unwind-safe-poison-locks
kind: grooming
state: resolved
status_text: resolved (2026-12-31, task FFI009-assert-unwind-safe-poison-locks, PR #1169)
title: `AssertUnwindSafe` and poison-recovering locks unchanged (hardening)
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: `AssertUnwindSafe` and poison-recovering locks unchanged (hardening)
evidence: `AssertUnwindSafe` (`common.rs:20,29,38,57`) and poison-recovering locks (`handles/mod.rs:63-65`) unchanged; no concrete broken-handle state.
action: harden: replace `AssertUnwindSafe` and poison-recovering locks; no concrete broken-handle state
source: docs/ffi/agreed-findings.md
plan: PT-26
updated: 2027-01-01
---

- Evidence: `AssertUnwindSafe` (`common.rs:20,29,38,57`) and poison-recovering locks (`handles/mod.rs:63-65`) unchanged; no concrete broken-handle state.
- Status: resolved
- PR: #1169
- Resolved (2026-12-31, task FFI009-assert-unwind-safe-poison-locks): ENV/DBC/STMT/DESC handles carry a poison
  flag (a statement poisons its implicit descriptors); `sync.rs` reports a
  recovered lock poison on the current thread; the FFI panic firewall poisons
  the handle on a caught panic or recovered poison and rejects later calls
  with `HY000` while teardown (`SQLFreeHandle`, `SQLFreeStmt(SQL_DROP)`,
  `SQLDisconnect`) and diagnostic reads stay available; the async
  worker poisons the statement on panic; `AssertUnwindSafe` is removed from
  `common.rs`.
