---
id: WFL021-queue-lanes-stale-staging-text
kind: issue
state: resolved
status_text: resolved (2026-12-30, task W19, PR #1138)
title: `queue-lanes.md:1518-1527` stale staging text
date: 2026-12-27
track: workflow
priority: low
effort: M
rationale: `queue-lanes.md:1518-1527` stale staging text
evidence: `docs/queue-lanes.md`
action: update `queue-lanes.md:1518-1527` to say the proposer file is applied and only the remaining drafts are pending.
source: docs/workflow/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence: `docs/queue-lanes.md:1518-1527` says
  `.claude/agents/queue-proposer.md` is "proposed" and the lane-next edits are
  pending; `.claude/agents/queue-proposer.md` exists;
  `.claude/commands/queue.md:29-31` has lane next; `docs/queue-progress.md:528-529`
  says applied 2026-12-24.
- Problem: stale staging text; residual of W5.
- Smallest fix: update `queue-lanes.md:1518-1527` to say the proposer file is
  applied and only the remaining drafts are pending.
- Scope: one docs-only PR.
- Status: open (new, W21).
- Task: W19
- PR: #1138
- Resolved (2026-12-30, task W19): `docs/queue-lanes.md` says the
  `queue-proposer.md` rename and the lane-next/checkpoint edits are applied and
  only the remaining drafts are pending; no behavior change.
