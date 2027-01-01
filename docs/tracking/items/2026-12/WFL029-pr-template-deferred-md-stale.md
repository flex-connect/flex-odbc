---
id: WFL029-pr-template-deferred-md-stale
kind: issue
state: resolved
status_text: resolved (2026-12-31, task W29, PR #1175)
title: PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md`
date: 2026-12-27
track: workflow
priority: low
effort: L
rationale: PR template and `task-reviewer.md` still say record deferrals in `docs/deferred.md`
evidence: `.github/PULL_REQUEST_TEMPLATE.md`, `.claude/agents/task-reviewer.md`
action: change both references to `docs/deferred/open.md`.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-20
updated: 2026-12-31
---

- Evidence: `.github/PULL_REQUEST_TEMPLATE.md:10` says "Review findings are
  resolved or explicitly deferred in `docs/deferred.md`";
  `.claude/agents/task-reviewer.md:46-47` says "records an explicit deferral
  in `docs/deferred.md`"; new items go to `docs/deferred/open.md` plus the
  archive (`CLAUDE.md:94,133`).
- Problem: the write target is the index, not `docs/deferred/open.md`.
- Smallest fix: change both references to `docs/deferred/open.md`.
- Scope: one docs-only PR (the `.claude/` edit is operator-applied).
- Status: open (from the Grok review reconciliation, Grok 2026-12-24 m6;
  re-verified at HEAD `6561b2ee`).
- PR: #1175
- Resolved (2026-12-31, task W29): `.github/PULL_REQUEST_TEMPLATE.md:10` now
  points at `docs/deferred/open.md`, and
  `docs/agent-changes/task-reviewer-deferred-path.md` carries the exact
  operator-applied wording for `.claude/agents/task-reviewer.md:46-47`.
