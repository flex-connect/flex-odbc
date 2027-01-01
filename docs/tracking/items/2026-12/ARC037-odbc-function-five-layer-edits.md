---
id: ARC037-odbc-function-five-layer-edits
kind: grooming
state: deferred
status_text: open
title: each ODBC function forces edits across five layers and three languages
date: 2026-12-27
track: architecture
priority: medium
effort: L
rationale: each ODBC function forces edits across five layers and three languages
evidence: Correction: cross-implementation conformance is by design (ADR 0015); the codegen half is deferred; the sample follow-up split is docs-only.
action: deferred; the sample follow-up split landed; the codegen half stays deferred
source: docs/workflow/agreed-findings.md
plan: PT-22
updated: 2026-12-31
---

- Correction: cross-implementation conformance is by design (ADR 0015); the
  codegen half is deferred; the sample follow-up split is docs-only.
- Disposition: accepted (partial, medium) → `11-sample-followup-doc`.
- Progress (2026-12-31): re-evaluated and kept deferred. The codegen half
  covers the per-operation metadata duplicated in C#/Java `GrpcService`
  (`GovernedOperation`, `BuildContext`, `Shape`, `ErrorResponse`) and the mock
  sidecar (`Operation`, `request_operation`, `unimplemented_reply`,
  `page_bounds_violation`); the Rust sample uses the typed SDK `Router`.
  Handler bodies, capability bits, and reply construction are not generatable.
  Reopen trigger unchanged.
