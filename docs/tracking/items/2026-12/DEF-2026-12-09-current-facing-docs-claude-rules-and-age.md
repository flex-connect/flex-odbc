---
id: DEF-2026-12-09-current-facing-docs-claude-rules-and-age
kind: def
state: resolved
status_text: resolved
title: Current-facing docs, `.claude/rules`, and agent-file drift cleared
date: 2026-12-09
track: docs
order: 181
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, in `fix/architecture-audit-closeout`
- Observed: the 2026-12-09 documentation audit (D1–D21) and a backlog of
  `.claude/rules` and agent-file entries still described the pipe-era
  transport, stale export/wide counts, and superseded behavior. `README.md`,
  `BUILD.md`, `DEVELOPMENT.md`, and `docs/grpc-deployment.md` had already been
  refreshed; the remaining drift was in `CLAUDE.md`, `docs/roadmap.md`, the two
  path-scoped rule files, and the agent/skill files. The queue's sensitive-file
  guard had deferred every `.claude/` write to an interactive session.
- Resolved: this PR brings `CLAUDE.md` (gRPC-only transport, configuration,
  lifecycle, follow-ups), `docs/roadmap.md` (landed Phase 5/9 surface, docs
  pass), `.claude/rules/wire-protocol.md` (gRPC envelope, catalog/auth/scroll
  entries, attribute deadlines, cancellation), and
  `.claude/rules/odbc-behavior.md` (30 wide entrypoints, 60 ids/88 symbols,
  descriptor/row-wise/array binding, statement cancel, `SQLEndTran`, cursor
  fetch, `SQL_ATTR_ROW_NUMBER`, current catalog surface) current. It also
  applies the pending spec-precedence and OS-code rule updates to the
  architecture-evaluator, architecture-cartographer, task-tester, task-coder,
  task-reviewer, and task-architect agent files and the test-author skill,
  records the resolution status in `docs/architecture/agreed-findings.md` and
  `docs/architecture/doc-code-audit.md`, and corrects the replay `--sidecar`
  path in `CLAUDE.md`. The older rule-file entries below are superseded by this
  pass.
- Needed: nothing.
