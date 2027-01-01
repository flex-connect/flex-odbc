---
id: DP006-live-handles-public-visibility
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp6-live-handles-visibility, PR #1013)
title: `live_handles` is `pub` though only tests call it
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: `live_handles` is `pub` though only tests call it
evidence: `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/handles/mod.rs`
action: Mark `live_handles` `#[cfg(test)] pub(crate)` and remove it from the `pub use` list (or gate the re-export with `#[cfg(test)]`).
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-28
---

- **Evidence.** `pub fn live_handles()` at
  `sdk/src/odbc/handles/registry.rs:389`; re-exported `pub` at
  `sdk/src/odbc/handles/mod.rs:34`; only callers
  `sdk/src/odbc/ffi/allocation.rs:491,499,505,513`, all inside `#[cfg(test)]`
  tests.
- **Pattern / anti-pattern.** Over-broad visibility.
- **Problem.** Visibility is wider than the crate/harness needs; the function
  is a test-only count. The memory ledger records `live_handles()` as an
  instrumentation gap (`docs/memory/agreed-findings.md:509`), not a finding; the
  visibility is a design-pattern concern.
- **Smallest proposed fix.** Mark `live_handles` `#[cfg(test)] pub(crate)` and
  remove it from the `pub use` list (or gate the re-export with `#[cfg(test)]`).
- **Scope.** One reviewable PR.
- **Status.** open.
- **Grok cross-reference (2026-12-27).** Grok 2026-12-24 M7 (matched in
  substance; Grok's scope is broader: all handle/registry `pub use` items at
  `handles/mod.rs:24-34`, not only `live_handles`). This ledger keeps DP6
  scoped to `live_handles`; the broader visibility surface is noted in the
  reconciliation.
- **Decision (2026-12-27):** folded into architecture ARC058
  (`11-visibility-facade`); marked covered by ARC058. **Status:** covered by
  ARC058.
- Resolved (2026-12-28, task refactor-dp6-live-handles-visibility, PR #1013): narrowed `live_handles` to `#[cfg(test)] pub(crate)`.
