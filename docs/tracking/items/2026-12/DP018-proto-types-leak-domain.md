---
id: DP018-proto-types-leak-domain
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp18-proto-boundary, PR #1019)
title: Wire proto types leak into descriptor and conversion domain data
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: Wire proto types leak into descriptor and conversion domain data
evidence: `sdk/src/odbc/descriptor/mod.rs`, `sdk/src/odbc/descriptor/record.rs`, `sdk/src/odbc/convert/value.rs`
action: Map proto `Column`/`Cell`/`Value` to domain types at the boundary and keep proto types out of descriptor records and conversion.
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-28
---

- **Evidence.** `descriptor/mod.rs:24` `use flex_odbc_proto::Column`;
  `descriptor/record.rs:79-80` `DescriptorRecord { pub column: Column }`;
  `convert/value.rs:9` imports proto `Cell`/`Column`/`Value` and
  `value_from_cell` (`:35`) works on them.
- **Pattern / anti-pattern.** Wire types leak into domain data.
- **Problem.** Descriptor records and conversion code depend on generated
  proto types, so a wire-schema change ripples into domain modules.
- **Smallest proposed fix.** Map proto `Column`/`Cell`/`Value` to domain types
  at the boundary and keep proto types out of descriptor records and
  conversion.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L7);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp18-proto-boundary, PR #1019): encapsulated the proto-typed fields on `Cursor`, `ResultSet`, and `TypeInfo`.
