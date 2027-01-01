---
id: DP014-descriptor-diags-public
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp14-descriptor-diags-private)
title: `Descriptor.diags` is `pub`
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: `Descriptor.diags` is `pub`
evidence: `sdk/src/odbc/descriptor/mod.rs`
action: Make `diags` private and expose the needed accessor(s).
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-28
---

- **Evidence.** `Descriptor.diags` is `pub` (`descriptor/mod.rs:204`), unlike
  the private handle fields.
- **Pattern / anti-pattern.** Over-broad visibility.
- **Problem.** The diagnostic sink is exposed as a public field, so callers
  can mutate it directly instead of going through the descriptor's methods.
- **Smallest proposed fix.** Make `diags` private and expose the needed
  accessor(s).
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L3);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp14-descriptor-diags-private): made
  `Descriptor.diags` private and added `Descriptor::diags()`; callers use the
  accessor.
