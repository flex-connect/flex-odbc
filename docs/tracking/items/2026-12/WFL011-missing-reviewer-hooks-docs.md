---
id: WFL011-missing-reviewer-hooks-docs
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W11, PR #1126)
title: §4.1 names `block-reviewer-writes.mjs` and `second-family-reviewer` as applied; neither exists
date: 2026-12-27
track: workflow
priority: medium
effort: L
rationale: §4.1 names `block-reviewer-writes.mjs` and `second-family-reviewer` as applied; neither exists
evidence: `.claude/` hooks/agents, `docs/ai-assisted-development.md`
action: reword §4.1 to say the hook and `second-family-reviewer` are pending the operator-applied drafts, or apply the drafts.
source: docs/workflow/agreed-findings.md
plan: PT-06
updated: 2026-12-31
---

- Evidence: `docs/ai-assisted-development.md:344-345` ("writes denied by the
  `block-reviewer-writes.mjs` hook"), `:86` (`second-family-reviewer` row),
  `:110-113` (spawn list), `:165-167` ("wired through the operator-applied
  draft"). `.claude/hooks/` contains only `block-agent-worktree-isolation.mjs`,
  `block-primary-checkout-edits.mjs`, `read-guard.mjs`; `.claude/agents/` has no
  `second-family-reviewer.md`; drafts
  `docs/agent-changes/reviewer-readonly-hooks.md:5` and
  `docs/agent-changes/second-family-reviewer.md:7` are `Status: open`;
  `.claude/agents/task-reviewer.md:4` and `.claude/agents/task-pr-watcher.md:4`
  still have write-capable shells.
- Problem: the guide describes a read-only enforcement hook and a role that are
  not in the tree; the reviewer and PR-watcher still have write-capable shells.
- Smallest fix: reword §4.1 to say the hook and `second-family-reviewer` are
  pending the operator-applied drafts, or apply the drafts.
- Scope: one docs-only PR (or operator-applied `.claude/` drafts).
- Status: open (new, W11). Related prior: WFL056-readonly-roles-write-shells, WFL049-self-review-auto-merge.
- Grok cross-reference (2026-12-27): Grok 2026-12-24 H1 and M7 (matched; no
  `second-family-reviewer` or `block-reviewer-writes.mjs` in the tree; the
  reviewer and PR-watcher still have write-capable shells).
- PR: #1126
- Resolved (2026-12-30, task W11): `docs/ai-assisted-development.md` §3, §3.1,
  and §4.1 now describe the `block-reviewer-writes.mjs` hook and
  `second-family-reviewer` as pending the operator-applied drafts
  `docs/agent-changes/reviewer-readonly-hooks.md` and
  `docs/agent-changes/second-family-reviewer.md`; the `.claude/` drafts stay
  operator-applied. The risky-diff trigger is `scripts/check-risky-diff.ps1`
  with `-SelfTest`.
