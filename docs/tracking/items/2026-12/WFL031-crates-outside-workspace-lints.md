---
id: WFL031-crates-outside-workspace-lints
kind: issue
state: resolved
status_text: resolved (2026-12-30, task WFL052-lint-guardrails-crate-opt-in, PR #1120)
title: `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `fuzz`, `installer/custom-action`, and `tools/dm-proxy` are outside the workspace lints
evidence: `Cargo.toml`, `installer/custom-action/Cargo.toml`, `tools/dm-proxy/Cargo.toml`
action: add the workspace lints (or a reasoned crate-level allow) to the three standalone crates, or record the decision that they are out of scope.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `Cargo.toml:15-17` excludes `fuzz`;
  `installer/custom-action/Cargo.toml:12` and `tools/dm-proxy/Cargo.toml:16`
  declare their own `[workspace]`; none has `[lints] workspace = true`.
- Problem: these crates do not get the workspace lint guardrails.
- Smallest fix: add the workspace lints (or a reasoned crate-level allow) to
  the three standalone crates, or record the decision that they are out of
  scope.
- Scope: one PR in the three `Cargo.toml` files (or a docs note).
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m10;
  re-verified at HEAD `6561b2ee`).
- Task: WFL052-lint-guardrails-crate-opt-in
- PR: #1120
- Resolved (2026-12-30, task WFL052-lint-guardrails-crate-opt-in): `fuzz/Cargo.toml`,
  `installer/custom-action/Cargo.toml`, and `tools/dm-proxy/Cargo.toml` mirror
  the root `[workspace.lints.rust]` and `[workspace.lints.clippy]` tables as
  direct `[lints.rust]`/`[lints.clippy]` tables (each crate is its own
  workspace, so `[lints] workspace = true` cannot inherit the root tables);
  the source fallout is fixed (SAFETY comments, `drop(...)` for must-use
  results) and `standalone_manifests_mirror_workspace_lints` in
  `test-harness/tests/workspace_lints.rs` enforces the mirror.
