---
id: DP010-long-functions-ratchet
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp10-long-functions, PR #1021)
title: Long functions remain: 44 over 120 lines, 4 over 200; 30 `too_many_lines` allows in `sdk/src`
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: Long functions remain: 44 over 120 lines, 4 over 200; 30 `too_many_lines` allows in `sdk/src`
evidence: `sdk/src/odbc/attributes.rs`, `sdk/src/odbc/ffi/diagnostics.rs`, `sdk/src/setup_engine/engine.rs`, `sdk/src/connstr.rs`
action: Split the four functions over 200 lines first, and turn the allows into a ratchet that can only go down.
source: docs/design-patterns/agreed-findings.md
plan: PT-22
updated: 2026-12-28
---

- **Evidence.** 44 non-test functions in `sdk/src` are over 120 lines, 4 are
  over 200: `attributes.rs:614` `set` (231 lines, allow at `:613`),
  `ffi/diagnostics.rs:281` `SQLGetDiagField` (222, allow at `:280`),
  `setup_engine/engine.rs:661` `run_inner` (216, allow at `:660`),
  `connstr.rs:630` `validate_property` (206, allow at `:629`). Others:
  `fetch_rowset` (`fetch.rs:1974`, 198), `oauth_flow.rs:657` `run` (197, allow
  at `:656`), `plan_connect` (`setup_glue.rs:74`, 179, allow at `:73`). 30
  `#[allow(clippy::too_many_lines)]` sites in `sdk/src` at HEAD (Grok counted
  29 at `17758d42`), and `too_many_arguments` allows (Grok counts 14).
- **Pattern / anti-pattern.** Long Method.
- **Problem.** Long functions are harder to review, and AI edits can break a
  branch that is off screen. The lint is `warn` and the gate runs
  `-D warnings`, so the allows are the only thing keeping the gate green;
  there is no bound on new allows in `sdk/src` (DP5 covers the server crate).
- **Smallest proposed fix.** Split the four functions over 200 lines first,
  and turn the allows into a ratchet that can only go down.
- **Scope.** One reviewable PR per function or family.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M9);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp10-long-functions, PR #1021): split the long functions and ratcheted the `too_many_lines` allows.
