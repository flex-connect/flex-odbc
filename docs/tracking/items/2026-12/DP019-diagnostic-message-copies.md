---
id: DP019-diagnostic-message-copies
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp19-shared-diag-messages)
title: A few diagnostic message copies remain
date: 2026-12-27
track: design-patterns
priority: low
effort: S
rationale: A few diagnostic message copies remain
evidence: `sdk/src/odbc/ffi/statement/bulk.rs`, `sdk/src/odbc/connect.rs`, `sdk/src/odbc/enumerate.rs`, `sdk/src/odbc/auth/oauth_flow.rs`
action: Use `INVALID_LENGTH_MESSAGE` and the shared sidecar-communication message helper.
source: docs/design-patterns/agreed-findings.md
plan: PT-17, PT-26
updated: 2026-12-28
---

- **Evidence.** `ffi/statement/bulk.rs:606` `"Invalid string or buffer length"`
  next to `INVALID_LENGTH_MESSAGE` (`diag.rs:62`); `"Sidecar communication
  failed"` built by hand in `connect.rs:745,1092`, `enumerate.rs:371`, and
  `auth/oauth_flow.rs:772,815` (Grok cites `bulk.rs:460`,
  `connect.rs:744,1092`, `enumerate.rs:371`, `oauth_flow.rs:772` at
  `17758d42`).
- **Pattern / anti-pattern.** Duplicated message literals.
- **Problem.** Message copies drift from the shared constants/helpers.
- **Smallest proposed fix.** Use `INVALID_LENGTH_MESSAGE` and the shared
  sidecar-communication message helper.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L8);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp19-shared-diag-messages): extracted
  `sidecar_communication_message`, used `INVALID_LENGTH_MESSAGE`, and
  replaced the hand-built diagnostic message copies.
