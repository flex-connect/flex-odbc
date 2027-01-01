---
id: DP011-mock-sidecar-mod-dispatch
kind: issue
state: resolved
status_text: resolved (2026-12-29, task DP11, PR #1085)
title: Mock sidecar `mod.rs` is 10,741 lines with string-based mode dispatch
date: 2026-12-27
track: design-patterns
priority: medium
effort: L
rationale: Mock sidecar `mod.rs` is 10,741 lines with string-based mode dispatch
evidence: `test-harness/src/bin/mock_sidecar/mod.rs`
action: Parse `MOCK_SIDECAR_MODE` once into an enum, and move the remaining mode handling and reply builders out of `mod.rs`.
source: docs/design-patterns/agreed-findings.md
plan: PT-23
updated: 2026-12-31
---

- **Evidence.** `test-harness/src/bin/mock_sidecar/mod.rs` is 10,741 lines at
  HEAD (Grok counted 10,740 at `17758d42`; about 7,395 before its test module
  at `:7396`). Handlers are split into `handlers/*.rs`, but `mod.rs` still
  holds the mode dispatch and reply builders (Grok counts 74 functions). The
  mode list in the header doc (`:9-12`) is a long set of mode strings, and
  `mod.rs` has 78 `mode == "..."` / `starts_with` checks at HEAD (Grok counted
  about 75).
- **Pattern / anti-pattern.** God module; stringly-typed dispatch.
- **Problem.** Most ABI tests depend on this fixture. A typo in a mode string
  is not caught by the compiler, and the file is hard to review.
- **Smallest proposed fix.** Parse `MOCK_SIDECAR_MODE` once into an enum, and
  move the remaining mode handling and reply builders out of `mod.rs`.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 M10);
  re-verified at HEAD `45489c17`.
- PR: #1085
- Resolved (2026-12-29, task DP11): parsed `MOCK_SIDECAR_MODE` once into a `Mode` enum in `mode.rs`, replaced string mode checks with enum matches, and moved mode dispatch and reply builders into `handlers/dispatch.rs` and `handlers/reply.rs`, leaving `mod.rs` with entry point, docs, shared state, fixtures, and tests.
