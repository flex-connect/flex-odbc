---
id: WFL104-token-opt-usage-open-questions
kind: def
state: resolved
status_text: resolved (2027-01-01, answered open questions 1-3, 9, and 10 from OpenRouter activity, transcripts, and queue logs)
title: token-optimization open questions 1-3, 9, and 10 wait for a week of per-model usage data
date: 2026-12-26
track: workflow
order: 4
priority: low
effort: S
rationale: open questions 1-3, 9, and 10 need a week of per-model usage data from the PR #993 logging
evidence: `docs/deferred/open.md:21-24`, `docs/deferred/archive/2026-12.md:26-31`, `docs/agent-changes/token-opt-followup.md:53-89`, `scripts/queue-usage.ps1`
action: after a week, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`) and record the answers in `docs/agent-changes/token-opt-followup.md`
summary: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data. After a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer the questions, and record the answers in `docs/agent-changes/token-opt-followup.md`.
source: docs/deferred/archive/2026-12.md
updated: 2027-01-01
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data.
- Expected: the analysis's measurement gate — compare prompt volume, uncached tokens/turn, cache hit, cost/day, turns/task, thinking ratio, compactions, and blocked/rework rate against the pre-change baseline.
- Needed: after a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer questions 1-3, 9, and 10, and record the answers in `docs/agent-changes/token-opt-followup.md`; then decide the remaining operator-applied drafts.
- Resolved (2027-01-01): answered open questions 1-3, 9, and 10 from OpenRouter activity, transcripts, and queue logs.

## Answers (2027-01-01)

Data: OpenRouter activity (Dec 26-Jan 1 UTC), Claude Code transcripts with provider per request, queue logs, and per-request generation details (Dec 23-25 UTC only). `usage-model` lines cover Dec 28-31 only.

1. **Cost model:** DeepSeek prompt share since Dec 26: Pareto 82.3%, Morph 10.8%, Cohere 4.8%, DeepInfra 2.1%. The old $0.075/$0.0015/$0.30 basis matches Pareto's old off-peak price. Pareto's current prices keep the same ratios, so 256K stays cheapest; 192K and 160K still cost more. Peak and fallback prices do not change the ranking.
2. **Large-prompt misses:** Dec 26-Jan 1: 599 misses, 46.8M uncached (25.6% of uncached). Other 239 (20.1M), idle gap > 5 min 150 (17.7M), after compaction 140 (4.6M), first in track 51 (1.9M), provider switch 19 (2.6M). Most "other" misses are one-turn drops to the static prefix (~14K/~20K cached) in the main agent. Cheapest fix: cut idle gaps over 5 minutes, and keep the prompt prefix stable.
3. **Provider burst:** switches per session fell from 195 in 568 sessions (Dec 18-24) to 27 in 541 sessions (Dec 26-Jan 1). Dec 24 records show Pareto 429 followed by DeepInfra 200, so those were provider rate limits. Credit errors are 402/403 and stop the request. After Dec 26 there is no per-request status data.
9. **Per-subagent usage:** `modelUsage` splits by preset, not role. `deepseek-quick` is mostly coder, tester, and PR watcher; `deepseek-standard` mixes the main agent and the reviewer. Use subagent transcripts for a role split. `usage total` counts only the main agent (1,064M vs 3,298M prompt tokens in `usage-model`, Dec 28-31).
10. **Priorities:** cost with cache hit >= 95% first, prompt volume second, small context last. Next: lane permissions, one gate owner with reuse, maintenance fast path, scripted triage and PR follow-up, fewer idle gaps. Keep 256K.
