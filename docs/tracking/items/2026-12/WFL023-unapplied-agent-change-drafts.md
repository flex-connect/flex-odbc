---
id: WFL023-unapplied-agent-change-drafts
kind: issue
state: resolved
status_text: resolved (2026-12-29, task W23, PR #1076)
title: workflow fixes sit in unapplied `docs/agent-changes/` drafts; the doc lint hides drift
date: 2026-12-27
track: workflow
priority: high
effort: L
rationale: workflow fixes sit in unapplied `docs/agent-changes/` drafts; the doc lint hides drift
evidence: `docs/agent-changes/`, `scripts/check-agent-docs.ps1`
action: track open drafts in the backlog with an age and warn when a draft is older than N days; remove `$PendingOperatorChanges` once drafts are applied; make the rule-size budget fail (already does once `odbc-behavior.md` is gone); add `.claude/commands/` and `.claude/skills/` to the scan; set a regular operator time to apply drafts.
source: docs/workflow/agreed-findings.md
plan: PT-06, PT-21
updated: 2026-12-31
---

- Evidence: `docs/agent-changes/` holds 27 drafts still marked open/proposed,
  including `second-family-reviewer.md:7`, `reviewer-readonly-hooks.md:5`,
  `settings-guardrails.md:5`, `task-architect-fixture-revision-trailer.md:4`,
  `queue-checkpoint-command.md:6`, `queue-proposer-agent.md:5`,
  `architecture-evaluator-setup-path.md:4`,
  `sql-attr-max-length-behavior-rule.md:5`, and
  `browse-connect-wire-rule.md:5`. `scripts/check-agent-docs.ps1:23-30`
  `$PendingOperatorChanges` drops findings for known bad tokens while the draft
  file exists; `:52-58` scans only `CLAUDE.md`, `.claude/agents`,
  `.claude/rules`, `docs/ai-assisted-development.md`, and `docs/queue-*.md`
  (not `.claude/commands/` or `.claude/skills/`); `:338-346` still downgrades
  an oversized rule file to a warning while `odbc-behavior.md` exists (dead
  code after the 2026-12-25 split). `rules-split.md:5` and
  `task-architect-deferred-read.md:4` are applied 2026-12-25, so Grok's list is
  partly stale.
- Problem: the lane design is safe (agents cannot change their own rules), but
  there is no pressure to apply drafts; fixes pile up and the checks that
  should show the drift are turned down while a draft waits. Agents keep
  reading stale rules and broken commands.
- Smallest fix: track open drafts in the backlog with an age and warn when a
  draft is older than N days; remove `$PendingOperatorChanges` once drafts are
  applied; make the rule-size budget fail (already does once `odbc-behavior.md`
  is gone); add `.claude/commands/` and `.claude/skills/` to the scan; set a
  regular operator time to apply drafts.
- Scope: one PR in `scripts/check-agent-docs.ps1` plus a self-test and a
  backlog/docs note; the draft applications are operator-applied.
- Status: open (partly fixed; from the Grok review reconciliation, Grok
  2026-12-24 H2; re-verified at HEAD `6561b2ee`).
- PR: #1076
- Resolved (2026-12-29, task W23): `scripts/check-agent-docs.ps1` now scans
  `.claude/commands/**/*.md` and `.claude/skills/**/*.md`, warns when an open
  `docs/agent-changes/` draft is older than `-DraftMaxAgeDays` (default 14
  days), skips `YYYY`/`NNNN`/`MMMM` placeholder tokens, and always fails an
  oversized rule file (the dead `odbc-behavior.md` pending-warning branch is
  removed). `$PendingOperatorChanges` stays for the open drafts it suppresses
  (`queue-checkpoint-command.md`, `task-architect-replay-path.md` including
  the new `.claude/skills/odbc-test-author/SKILL.md` entry, and
  `queue-proposer-agent.md`); the open `task-architect-replay-path.md` draft
  is extended to cover the skill file. Self-test covers the new cases.
