---
id: DP003-setup-dialog-god-module
kind: issue
state: resolved
status_text: resolved (2026-12-29, task DP3, PR #1086)
title: `setup_engine/dialog.rs` is a 7,409-line god module mixing dialog model, Win32 adapter, and test hooks
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: `setup_engine/dialog.rs` is a 7,409-line god module mixing dialog model, Win32 adapter, and test hooks
evidence: `sdk/src/setup_engine/dialog.rs`
action: Split into `dialog/mod.rs` (model), `dialog/win32.rs` (Win32 adapter), and keep the test hooks behind `#[cfg(test)]` in the adapter; add a `large_file_splits.rs` guard.
source: docs/design-patterns/agreed-findings.md
plan: PT-23
updated: 2026-12-31
---

- **Evidence.** `sdk/src/setup_engine/dialog.rs` is 7,409 lines total;
  `#[cfg(test)]` module at `:5834`; non-test ~5,833 lines. `DialogModel` struct
  `:284-304` and impl `:306-919` (model layer `:284-1086`), `Win32Dialog`
  `:1088-1127` (40 lines), `#[cfg(windows)]` at `:1129`, `mod win32`
  `:1130-5833` (4,704 lines), `win32::run` `:1910-2079` (170 lines,
  `#[allow(clippy::too_many_lines)]` at `:1909`). Test hooks
  (`set_test_panic`, `set_test_script`, `set_headless`, `record_*`) are
  interleaved in `mod win32` (`:1360-1466`), already inside `#[cfg(test)]`.
- **Pattern / anti-pattern.** God module / mixed responsibilities.
- **Problem.** One file owns the dialog model, the Win32 window procedure and
  control creation, and the test hooks. The architecture ledger's "Accepted by
  design" accepts the Win32 adapter's placement in `setup_engine/dialog.rs`
  (ADR 0005 decision 13), not the monolithic file; `large_file_splits.rs` does
  not cover it. A change to the model or the Win32 adapter requires editing the
  same 5,833-line file.
- **Smallest proposed fix.** Split into `dialog/mod.rs` (model),
  `dialog/win32.rs` (Win32 adapter), and keep the test hooks behind
  `#[cfg(test)]` in the adapter; add a `large_file_splits.rs` guard.
- **Scope.** One reviewable PR.
- **Status.** open.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M6 (matched; same
  finding, Medium) and L11 (same file over the 3,000-line budget). Grok cites
  `mod win32` at `:1130-5834`; at HEAD the file is 7,409 lines with the test
  module at `:5834`.
- PR: #1086
- Resolved (2026-12-29, task DP3): split `sdk/src/setup_engine/dialog.rs` into
  `dialog/mod.rs` (window-free model), `dialog/win32.rs` (Win32 adapter with
  the test hooks behind `#[cfg(test)]`), `dialog/tests.rs` (model tests), and
  `dialog/win32/tests.rs` (adapter tests); added the `large_file_splits.rs`
  guard. Behavior-preserving; all 97 tests kept.
