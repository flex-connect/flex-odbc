---
id: DEF-2026-12-26-token-opt-compaction-window
kind: def
state: deferred
status_text: open
title: compaction window 256000 -> 192000/160000 decision waits for a week of per-model usage data
date: 2026-12-26
track: tooling
order: 1
priority: low
effort: S
rationale: 256000 is cheapest at today's uncached rate; 192000 is ~+4.7% cost for ~32% less prompt volume, so the decision waits for a week of per-model usage data
evidence: `docs/deferred/open.md:6-9`, `docs/deferred/archive/2026-12.md:5-10`, `.claude/settings.local.json:6`, `docs/agent-changes/token-opt-followup.md:75-77,98-101`, `scripts/queue-usage.ps1`
action: after a week of `usage-model` data (PR #993 logging), run `.\scripts\queue-usage.ps1 -Days 7` and decide 256000 vs 192000 (160000 only if ~94.3% hit is acceptable)
summary: the token-optimization analysis says 256000 is cheapest at today's uncached rate and 192000 is ~+4.7% cost for ~32% less prompt volume (160000 only holds ~94.3% cache hit); keep 256000 until a week of normal lane traffic with the per-model `usage-model` logging from PR #993, then run `.\scripts\queue-usage.ps1 -Days 7` and decide against the gate (cache hit >= 95%, cost <= baseline, rework not rising). Operator-applied setting in `.claude/settings.local.json`; not a repo change.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: `.claude/settings.local.json` sets `CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000` (primary and lane copies). The token-optimization analysis simulated the compaction window: 256000 is the cheapest at today's uncached rate ($0.075/M uncached, $0.0015/M cached, $0.30/M completion); 192000 cuts prompt volume ~32% but costs ~+4.7% at today's prices, and 160000 only holds ~94.3% cache hit. The analysis is recorded in `docs/agent-changes/token-opt-followup.md` (open question 6 and the remaining-drafts list).
- Expected: the analysis's measurement gate — cache hit >= 95%, cost <= baseline, and rework not rising; revert if cost rises above baseline, hit drops below 95%, or rework rises.
- Needed: after a week of normal lane traffic with the per-model `usage-model` logging from PR #993, run `.\scripts\queue-usage.ps1 -Days 7` and compare prompt volume, uncached tokens/turn, cache hit, cost/day, turns/task, thinking ratio, compactions, and blocked/rework rate against the pre-change baseline; then decide whether to keep 256000 or step to 192000 (160000 only if ~94.3% hit is acceptable). Operator-applied setting; not a repo change.
