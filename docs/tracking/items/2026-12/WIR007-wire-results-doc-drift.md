---
id: WIR007-wire-results-doc-drift
kind: issue
state: resolved
status_text: resolved (2026-12-31, task V7, PR #1179)
title: `wire-results.md` scroll-field and diagnostics lists drift from the proto
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: `wire-results.md` scroll-field and diagnostics lists drift from the proto
evidence: `.claude/rules/wire-results.md`
action: Correct the scroll sentence to `ExecuteRequest`/`ExecDirectRequest` and add the three diagnostics fields (or state the `EnumerateResponse` exception).
source: docs/wire/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- **Evidence.** `.claude/rules/wire-results.md:44-50,57-58`;
  `proto/statement.proto:15-19,77-100,173-180`; `proto/connection.proto:80-87`;
  `proto/driver.proto:238-246,278-285`.
- **Compatibility direction.** Docs vs proto.
- **Failure mode.** The rule says `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`; `PrepareRequest` has only
  `connection_id`/`statement_id`/`query`, while `ExecuteRequest` and
  `ExecDirectRequest` carry them. The diagnostics list omits
  `BrowseConnectResponse.diagnostics = 6`, `ParameterRowResult.diagnostics = 7`,
  and `BulkRowResult.diagnostics = 4`; `EnumerateResponse` has `sql_state = 3`
  but no diagnostics field, while the rule says diagnostics ride on every
  sql_state-bearing reply.
- **Problem.** The wire-results rule drifts from the proto.
- **Smallest proposed fix.** Correct the scroll sentence to
  `ExecuteRequest`/`ExecDirectRequest` and add the three diagnostics fields (or
  state the `EnumerateResponse` exception).
- **Scope.** One reviewable PR (docs only).
- **Status.** resolved (2026-12-31, task V7).
- PR: #1179
- Resolved (2026-12-31, task V7):
  `docs/agent-changes/wire-results-rule-drift.md` carries the exact
  operator-applied wording for `.claude/rules/wire-results.md:44-50,57-58`:
  the scroll sentence names `ExecuteRequest`/`ExecDirectRequest`, the
  diagnostics list adds `BrowseConnectResponse = 6`, `ParameterRowResult = 7`,
  and `BulkRowResult = 4`, and it states the `EnumerateResponse` exception.
