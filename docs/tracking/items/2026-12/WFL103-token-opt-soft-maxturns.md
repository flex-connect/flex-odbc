---
id: WFL103-token-opt-soft-maxturns
kind: def
state: resolved
status_text: resolved (2026-12-30, merged into WFL055-no-fast-feedback-turn-budgets)
title: soft `maxTurns` cap on `task-coder`/`task-tester` waits for CLI frontmatter support verification
date: 2026-12-26
track: workflow
order: 3
priority: low
effort: S
rationale: optional soft `maxTurns` cap on `task-coder`/`task-tester`; CLI frontmatter support unverified
evidence: `docs/deferred/open.md:16-19`, `docs/deferred/archive/2026-12.md:19-24`, `.claude/agents/task-coder.md:1-6`, `.claude/agents/task-tester.md:1-6`, `docs/agent-changes/token-opt-followup.md:102-104`
action: verify the installed CLI supports `maxTurns` in agent frontmatter; trial or drop
summary: the token-optimization drafts propose an optional soft `maxTurns` cap on `task-coder` and `task-tester` only; verify the installed CLI supports a `maxTurns` frontmatter key first, then trial and measure turns/task and rework, or drop the item.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-30
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: the token-optimization drafts propose an optional soft `maxTurns` cap on `task-coder` and `task-tester` only; the installed CLI's support for a `maxTurns` frontmatter key has not been verified.
- Expected: the analysis's optional soft cap; verify the frontmatter key in the installed CLI first.
- Needed: verify the installed CLI supports `maxTurns` in agent frontmatter; if it does, trial a soft cap on `task-coder` and `task-tester` only and measure turns/task and rework; if not, drop the item.
- Resolved (2026-12-30, merged into `WFL055-no-fast-feedback-turn-budgets`): the soft `maxTurns` cap is the
  same work as WFL055-no-fast-feedback-turn-budgets's "maxTurns on every agent"; `docs/agent-changes/settings-guardrails.md`
  §8 already drafts `maxTurns` for every agent. Tracked in WFL055-no-fast-feedback-turn-budgets.
