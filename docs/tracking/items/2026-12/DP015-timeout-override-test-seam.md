---
id: DP015-timeout-override-test-seam
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp15-provider-test-seam)
title: `TIMEOUT_OVERRIDE_MS` test seam is not behind `test-seams`
date: 2026-12-27
track: design-patterns
priority: low
effort: M
rationale: `TIMEOUT_OVERRIDE_MS` test seam is not behind `test-seams`
evidence: `sdk/src/setup_engine/provider.rs`
action: Gate the static and setter with `#[cfg(any(test, feature = "test-seams"))]`.
source: docs/design-patterns/agreed-findings.md
plan: PT-13
updated: 2026-12-28
---

- **Evidence.** `setup_engine/provider.rs:35` `static TIMEOUT_OVERRIDE_MS:
  AtomicU64` and `:39` `pub fn set_provider_timeout_override` are not behind
  `test-seams`.
- **Pattern / anti-pattern.** Test seam in production.
- **Problem.** A test-only override ships in release builds and is reachable
  from production code.
- **Smallest proposed fix.** Gate the static and setter with
  `#[cfg(any(test, feature = "test-seams"))]`.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L4);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp15-provider-test-seam): gated
  `TIMEOUT_OVERRIDE_MS`, `set_provider_timeout_override`, and the override read
  behind `#[cfg(any(test, feature = "test-seams"))]`.
