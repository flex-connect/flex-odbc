---
id: DP013-take-cursor-ambiguous-name
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp13-drop-cursor, PR #1015)
title: `take_cursor` means both "check out" and "discard"
date: 2026-12-27
track: design-patterns
priority: low
effort: M
rationale: `take_cursor` means both "check out" and "discard"
evidence: `sdk/src/odbc/ffi/statement/exec.rs`, `sdk/src/odbc/handles/statement.rs`
action: Add a `drop_cursor` method for the discard case and keep `take_cursor` for checkout.
source: docs/design-patterns/agreed-findings.md
plan: PT-08
updated: 2026-12-28
---

- **Evidence.** `exec.rs:2249` `let _ = stmt.take_cursor();` drops the cursor;
  `take_cursor` is also the checkout used by `CursorGuard` (`fetch.rs:1439`)
  and other callers (`ffi/statement/mod.rs:285,837,1896`).
- **Pattern / anti-pattern.** Overloaded method name / ambiguous API.
- **Problem.** `take_cursor` means both "check out" and "discard"; a reader
  cannot tell whether the cursor is restored or dropped.
- **Smallest proposed fix.** Add a `drop_cursor` method for the discard case
  and keep `take_cursor` for checkout.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L2);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp13-drop-cursor, PR #1015): added `Statement::drop_cursor` for the discard case.
