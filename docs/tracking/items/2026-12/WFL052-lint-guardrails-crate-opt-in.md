---
id: WFL052-lint-guardrails-crate-opt-in
kind: grooming
state: resolved
status_text: resolved (2026-12-30, task WFL052-lint-guardrails-crate-opt-in, PR #1120)
title: lint guardrails are narrow, and 6 of 11 crates do not opt in
date: 2026-12-27
track: workflow
priority: high
effort: M
rationale: lint guardrails are narrow, and 6 of 11 crates do not opt in
evidence: Defect: `Cargo.toml:26-32` sets only `unsafe_op_in_unsafe_fn` and `clippy::undocumented_unsafe_blocks`; six member manifests lack `[lints] workspace = true`: `crates/flex-odbc-server`, `crates/flex-odbc-test-support`, `samples/rust-sample`, `sdk/abi-tests`, `test-harness`, `tools/client-simulator`; no `clippy.toml`.
action: add `[lints] workspace = true` to the six; add `unwrap_used`, `expect_used`, `panic`, `todo`, `dbg_macro`, `let_underscore_must_use`, `let_underscore_future`, `mem_forget`, `redundant_clone`, `needless_pass_by_value`, `large_futures`; `clippy.toml` with `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`; crate-level allows with a reason where a crate cannot meet a lint yet.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Defect: `Cargo.toml:26-32` sets only `unsafe_op_in_unsafe_fn` and
  `clippy::undocumented_unsafe_blocks`; six member manifests lack
  `[lints] workspace = true`: `crates/flex-odbc-server`,
  `crates/flex-odbc-test-support`, `samples/rust-sample`, `sdk/abi-tests`,
  `test-harness`, `tools/client-simulator`; no `clippy.toml`.
- Correction: `flex-odbc-server` has 0 unsafe; the real gap is `sdk/abi-tests`
  (1,483 unsafe) and `test-harness` (351). Adding `[lints] workspace = true`
  to those two immediately fails `undocumented_unsafe_blocks`, so the same PR
  adds SAFETY comments or a reasoned crate-level allow. `flex-odbc-oauth-callback`
  no longer exists.
- Fix shape: add `[lints] workspace = true` to the six; add `unwrap_used`,
  `expect_used`, `panic`, `todo`, `dbg_macro`, `let_underscore_must_use`,
  `let_underscore_future`, `mem_forget`, `redundant_clone`,
  `needless_pass_by_value`, `large_futures`; `clippy.toml` with
  `allow-unwrap-in-tests`, `allow-expect-in-tests`, `allow-panic-in-tests`;
  crate-level allows with a reason where a crate cannot meet a lint yet.
- Disposition: accepted (partial, medium) → `11-workspace-lint-guardrails`,
  merged with ARC084 (E3) because both edit the root `[workspace.lints]` and
  `clippy.toml`.
- Grok 2026-12-24: m10 (related; outside-workspace crates added as W31).
- PR: #1120
- Resolved (2026-12-30, task WFL052-lint-guardrails-crate-opt-in): the workspace lint guardrails landed in
  #781 (all six member crates opt in to `[lints] workspace = true`,
  `clippy.toml` added, the missing lints added); the W31 residual is closed
  by mirroring the root lint tables into `fuzz`, `installer/custom-action`,
  and `tools/dm-proxy` and enforcing the mirror with
  `standalone_manifests_mirror_workspace_lints`.
