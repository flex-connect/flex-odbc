---
id: WIR006-wire-protocol-doc-omissions
kind: issue
state: resolved
status_text: resolved (2026-12-31, task V6, PR #1182)
title: `wire-protocol.md` lists omit `get_type_info`/`end_tran`/`bulk`/`GetTypeInfoRequest`/`auth.proto`/`diagnostic.proto`; `service.proto` says pipe transport
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: `wire-protocol.md` lists omit `get_type_info`/`end_tran`/`bulk`/`GetTypeInfoRequest`/`auth.proto`/`diagnostic.proto`; `service.proto` says pipe transport
evidence: `.claude/rules/wire-protocol.md`, `proto/service.proto`
action: Add the three envelope entries and `GetTypeInfoRequest` to the rule lists, add `auth.proto`/`diagnostic.proto` to the domain-file list, and update the `service.proto` comment.
source: docs/wire/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- **Evidence.** `.claude/rules/wire-protocol.md:27-39,40-49,106-108,165-167`;
  `proto/driver.proto:78-85`; `proto/statement.proto:212-218`;
  `proto/service.proto:5-7`.
- **Compatibility direction.** Docs vs proto/code.
- **Failure mode.** The normative envelope list omits `get_type_info = 44`,
  `end_tran = 45`, `bulk = 46`; the "host sends every envelope entry today"
  list omits them; the page-carrying list omits `GetTypeInfoRequest`; the
  domain-file list omits `auth.proto` and `diagnostic.proto`;
  `proto/service.proto` still says "same envelope as the pipe transport"
  although the pipe transport is removed (ADR 0007 decision 6).
- **Problem.** The wire rule and proto comment drift from the proto and code.
- **Smallest proposed fix.** Add the three envelope entries and
  `GetTypeInfoRequest` to the rule lists, add `auth.proto`/`diagnostic.proto`
  to the domain-file list, and update the `service.proto` comment.
- **Scope.** One reviewable PR (docs + proto comment).
- **Status.** resolved (2026-12-31, task V6).
- PR: #1182
- Resolved (2026-12-31, task V6):
  `docs/agent-changes/wire-protocol-domain-files.md` carries the exact
  operator-applied wording for `.claude/rules/wire-protocol.md:170-175` (adds
  `auth` and `diagnostic` to the domain-file list); the `get_type_info = 44`,
  `end_tran = 45`, `bulk = 46`, and `GetTypeInfoRequest` list entries are
  already carried by `docs/agent-changes/type-info-request-rule.md`,
  `end-tran-forwarding-wire-rule.md`, and `bulk-operations-wire-rule.md`. The
  `proto/service.proto:5-8` header comment now states that gRPC is the only
  transport (ADR 0007 decision 6) and no longer mentions the pipe transport.
