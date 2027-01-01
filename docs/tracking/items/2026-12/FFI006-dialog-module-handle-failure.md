---
id: FFI006-dialog-module-handle-failure
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-a5-a6-dialog-handle, PR #1026)
title: `dialog_module_handle` ignores `GetModuleHandleExW` failure
date: 2026-12-27
track: ffi
priority: low
effort: M
rationale: `dialog_module_handle` ignores `GetModuleHandleExW` failure
evidence: `sdk/src/setup_engine/dialog.rs`
action: Check the return; on failure return an error or cancel instead of registering under a null module.
source: docs/ffi/agreed-findings.md
plan: PT-13, PT-26
updated: 2026-12-28
---

- **Evidence.** `sdk/src/setup_engine/dialog.rs:1638-1648` ignores the
  `GetModuleHandleExW` return; `module` stays null on failure.
- **Trigger.** `GetModuleHandleExW` fails (very unlikely).
- **Consequence.** `hinstance` stays null and the class would again be
  registered in the EXE namespace (the old FFI032 Critical case).
- **Problem.** The return value is not checked.
- **Smallest proposed fix.** Check the return; on failure return an error or
  cancel instead of registering under a null module.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24
  Minor 8); re-verified at HEAD `c5795686`.
- Resolved (2026-12-28, task refactor-a5-a6-dialog-handle, PR #1026): checked the `GetModuleHandleExW` result in `dialog_module_handle`.
