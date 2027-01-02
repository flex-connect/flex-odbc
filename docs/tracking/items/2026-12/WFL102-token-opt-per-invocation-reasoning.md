---
id: WFL102-token-opt-per-invocation-reasoning
kind: def
state: resolved
status_text: resolved (2027-01-01, not worth it; replace with scripted triage and scripted PR follow-up)
title: `CLAUDE_CODE_DISABLE_THINKING=1` trial on the `triage`/`pr-followup` labels waits for per-model usage data and preset verification
date: 2026-12-26
track: workflow
order: 2
priority: low
effort: S
rationale: reasoning is 57% of completion; the `triage` label runs `task-architect` on sonnet, and `CLAUDE_CODE_DISABLE_THINKING=1` is unverified on the DeepSeek presets
evidence: `docs/deferred/open.md:11-14`, `docs/deferred/archive/2026-12.md:12-17`, `scripts/queue-runner/triage.ps1:1255`, `scripts/queue-runner/delivery.ps1:2089`, `.claude/agents/task-triage.md:5`, `docs/agent-changes/token-opt-followup.md:65-71`
action: close; do the scripted triage and scripted PR follow-up item instead
summary: Checked Dec 26-Jan 1. Triage runs `task-triage` on `@preset/deepseek-standard[1m]` (87.2% thinking). pr-followup runs `task-architect` on standard[1m] plus `task-pr-watcher` on `@preset/deepseek-quick` (51.2% thinking). Thinking on both labels costs about $0.07 a day, the most the trial could save. `CLAUDE_CODE_DISABLE_THINKING=1` only omits the `thinking` parameter, and the standard preset sets `reasoning: medium, enabled`, so thinking most likely stays on. Scripting known triage errors and PR follow-up runs targets the full label cost, about $0.25 a day.
source: docs/deferred/archive/2026-12.md
updated: 2027-01-01
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: reasoning is 57% of completion tokens (12.31M of 21.47M in the 48h OpenRouter log); the `triage` label is 86.8% thinking and `architect` 63.8%. The `triage` label runs `--agent task-architect` on sonnet (not the `task-triage` subagent, which moved from haiku to sonnet in PR #995), so disabling thinking on the label would hit the architect's recovery reasoning. It is unverified whether `CLAUDE_CODE_DISABLE_THINKING=1` affects the configured DeepSeek presets at all.
- Expected: the analysis's reasoning trial — set `CLAUDE_CODE_DISABLE_THINKING=1` on `task-pr-watcher` and `task-triage` only (runner env), measure 7 days; keep only if quality/rework does not rise.
- Needed: after a week of `usage-model` data, confirm which models the `triage`/`pr-followup` labels actually run and whether `CLAUDE_CODE_DISABLE_THINKING=1` stops thinking on the configured preset; then trial on one label with a quality gate (rework rate, turns/task, blocked rate) and revert if quality drops. Do not disable architect thinking in recovery without a quality metric.
- Checked 2027-01-01 (Dec 26-Jan 1 data):
  - Since #1063 (Dec 28), triage starts `--agent task-triage` directly (`triage.ps1:1255`) on sonnet = `@preset/deepseek-standard[1m]`. pr-followup (`delivery.ps1:2089`) starts `task-architect` on standard[1m], which spawns `task-pr-watcher` on haiku = `@preset/deepseek-quick`.
  - Thinking share of completion: triage 87.2%, pr-followup 51.2%, architect label 64.8%. Cost share of DeepSeek cost: triage 1.6%, pr-followup 1.2%, architect 44.8%.
  - Thinking cost per day: triage about $0.06, pr-followup about $0.01. Both labels together cost about $0.25 a day.
  - `deepseek-standard` preset has `reasoning: {effort: "medium", enabled: true}`; `deepseek-quick` has no reasoning setting. Claude Code docs say the env var only omits `thinking` and the model may still think. OpenRouter keeps preset fields that the request does not send. So the env var most likely does not stop thinking here.
  - Since Dec 28: 8 of 14 triage verdicts were escalate, mostly known guard or lane errors. 144 of 166 follow-up verdicts were pending or merge.
- Decision: close as not worth it. Do the scripted triage and scripted PR follow-up item instead (queue-runner review D3 and E5).
- Resolved (2027-01-01): not worth it; replace with scripted triage and scripted PR follow-up.
