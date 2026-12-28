---
id: DEF-2026-12-26-token-opt-usage-open-questions
kind: def
state: deferred
status_text: open
title: token-optimization open questions 1-3, 9, and 10 wait for a week of per-model usage data
date: 2026-12-26
track: tooling
order: 4
priority: low
effort: S
rationale: open questions 1-3, 9, and 10 need a week of per-model usage data from the PR #993 logging
evidence: `docs/deferred/open.md:21-24`, `docs/deferred/archive/2026-12.md:26-31`, `docs/agent-changes/token-opt-followup.md:53-89`, `scripts/queue-usage.ps1`
action: after a week, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`) and record the answers in `docs/agent-changes/token-opt-followup.md`
summary: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data. After a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer the questions, and record the answers in `docs/agent-changes/token-opt-followup.md`.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data.
- Expected: the analysis's measurement gate — compare prompt volume, uncached tokens/turn, cache hit, cost/day, turns/task, thinking ratio, compactions, and blocked/rework rate against the pre-change baseline.
- Needed: after a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer questions 1-3, 9, and 10, and record the answers in `docs/agent-changes/token-opt-followup.md`; then decide the remaining operator-applied drafts.
