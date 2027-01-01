---
id: FFI005-unregister-class-result-ignored
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-a5-a6-dialog-handle, PR #1026)
title: failed `UnregisterClassW` result is ignored
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: failed `UnregisterClassW` result is ignored
evidence: `sdk/src/setup_engine/dialog.rs`
action: Check the `UnregisterClassW` result and retry/record the failure; fold into A3's class-lifetime fix.
source: docs/ffi/agreed-findings.md
plan: PT-13, PT-26
updated: 2026-12-28
---

- **Evidence.** `sdk/src/setup_engine/dialog.rs:1611-1618`
  (`UnregisterClassW` result is not checked).
- **Trigger.** `UnregisterClassW` fails, for example because another window
  still uses the class (A3).
- **Consequence.** A failed unregister is silent; the class remains registered
  with a stale `WNDPROC` (part of A3).
- **Problem.** The return value is ignored.
- **Smallest proposed fix.** Check the `UnregisterClassW` result and
  retry/record the failure; fold into A3's class-lifetime fix.
- **Scope.** One reviewable PR (with A3).
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24
  Minor 7); re-verified at HEAD `c5795686`.
- Resolved (2026-12-28, task refactor-a5-a6-dialog-handle, PR #1026): checked and recorded the `UnregisterClassW` result.
