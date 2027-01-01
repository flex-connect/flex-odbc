---
id: DP016-cursor-public-fields
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp16-cursor-encapsulation, PR #1012)
title: `Cursor` exposes public fields read directly by statement code
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: `Cursor` exposes public fields read directly by statement code
evidence: `sdk/src/odbc/result_set.rs`, `sdk/src/odbc/handles/statement.rs`
action: Make the fields private and expose the needed methods.
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-28
---

- **Evidence.** `Cursor` has public fields (`result_set.rs:409-418`: `page`,
  `next_row`, `exhausted`, `limit`, `delivered`, ...), read directly in
  `handles/statement.rs:2291-2300` (Grok cites `:2086-2095` at `17758d42`).
- **Pattern / anti-pattern.** Leaky encapsulation.
- **Problem.** Statement code reaches into cursor internals instead of using
  cursor methods, so cursor invariants are not enforced in one place.
- **Smallest proposed fix.** Make the fields private and expose the needed
  methods.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L5);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp16-cursor-encapsulation, PR #1012): made `Cursor` fields private.
