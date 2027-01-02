---
id: WFL101-token-opt-compaction-window
kind: def
state: resolved
status_text: resolved (2027-01-01, keep CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000; 192000 and 160000 not chosen)
title: compaction window 256000 -> 192000/160000 decision waits for a week of per-model usage data
date: 2026-12-26
track: workflow
order: 1
priority: low
effort: S
rationale: 256000 is cheapest at today's uncached rate; 192000 is ~+4.7% cost for ~32% less prompt volume, so the decision waits for a week of per-model usage data
evidence: `docs/deferred/open.md:6-9`, `docs/deferred/archive/2026-12.md:5-10`, `.claude/settings.local.json:6`, `docs/agent-changes/token-opt-followup.md:75-77,98-101`, `scripts/queue-usage.ps1`
action: after a week of `usage-model` data (PR #993 logging), run `.\scripts\queue-usage.ps1 -Days 7` and decide 256000 vs 192000 (160000 only if ~94.3% hit is acceptable)
summary: the token-optimization analysis says 256000 is cheapest at today's uncached rate and 192000 is ~+4.7% cost for ~32% less prompt volume (160000 only holds ~94.3% cache hit); keep 256000 until a week of normal lane traffic with the per-model `usage-model` logging from PR #993, then run `.\scripts\queue-usage.ps1 -Days 7` and decide against the gate (cache hit >= 95%, cost <= baseline, rework not rising). Operator-applied setting in `.claude/settings.local.json`; not a repo change.
source: docs/deferred/archive/2026-12.md
updated: 2027-01-01
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: `.claude/settings.local.json` sets `CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000` (primary and lane copies). The token-optimization analysis simulated the compaction window: 256000 is the cheapest at today's uncached rate ($0.075/M uncached, $0.0015/M cached, $0.30/M completion); 192000 cuts prompt volume ~32% but costs ~+4.7% at today's prices, and 160000 only holds ~94.3% cache hit. The analysis is recorded in `docs/agent-changes/token-opt-followup.md` (open question 6 and the remaining-drafts list).
- Expected: the analysis's measurement gate — cache hit >= 95%, cost <= baseline, and rework not rising; revert if cost rises above baseline, hit drops below 95%, or rework rises.
- Needed: after a week of normal lane traffic with the per-model `usage-model` logging from PR #993, run `.\scripts\queue-usage.ps1 -Days 7` and compare prompt volume, uncached tokens/turn, cache hit, cost/day, turns/task, thinking ratio, compactions, and blocked/rework rate against the pre-change baseline; then decide whether to keep 256000 or step to 192000 (160000 only if ~94.3% hit is acceptable). Operator-applied setting; not a repo change.
- Resolved (2027-01-01): keep `CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000`. Do not step to 192000 or 160000.

## Decision (2027-01-01)

Keep `CLAUDE_CODE_AUTO_COMPACT_WINDOW=256000`. Do not step to 192000 or 160000.

- Setting checked: 256000 in `.claude/settings.local.json` and in the lane1 and lane2 copies. Auto-compactions still trigger at ~223K tokens.
- Data: OpenRouter activity (UTC days), `queue-usage.ps1 -Days 7`, queue logs, and Claude Code transcripts. Baseline: Dec 18-24. After: Dec 26-Jan 1. `usage-model` lines exist only for Dec 28-31 (4 days, not 7).
- MiniMax review-trial spend stays in the totals but is kept out of the DeepSeek rates, shown as its own line: $16.59 on Dec 19-22, plus $0.001 on Dec 26 and $0.220 on Dec 27.

| Metric (DeepSeek) | Baseline Dec 18-24 | After Dec 26-Jan 1 | Gate |
|---|---:|---:|---|
| Cache hit | 97.25% | 96.95% | >= 95%: pass |
| Cost/day | $11.71 | $5.32 | <= baseline: pass |
| Cost/task (Dec 28-31 after) | $0.519 | $0.190 | |
| Prompt/request | 125.6K | 98.2K | |
| Tasks with a retry | 24.1% | 13.5% (Dec 28-31) | rework not rising: pass |
| Blocked events/task | 0.36 | 0.36 | pass |

- Cost model at current prices: Pareto prices fell by the same factor for uncached, cached, and completion, so the ratios match the earlier analysis. 256000 stays cheapest; 192000 is ~+4.7% cost; 160000 is ~+5.5% and ~94.3% hit.
- The window never changed, so the lower cost after Dec 26 comes from other changes: the Dec 26 preset change (`order` removed, `sort: price`), the token-optimization changes, and task mix.
- If 192000 is tested later, run a planned 7-day trial with `usage-model` logging and compare with Dec 28-31.
