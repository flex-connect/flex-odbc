---
id: DEF-2026-12-26-token-opt-per-invocation-reasoning
kind: def
state: deferred
status_text: open
title: `CLAUDE_CODE_DISABLE_THINKING=1` trial on the `triage`/`pr-followup` labels waits for per-model usage data and preset verification
date: 2026-12-26
track: tooling
order: 2
priority: low
effort: S
rationale: reasoning is 57% of completion; the `triage` label runs `task-architect` on sonnet, and `CLAUDE_CODE_DISABLE_THINKING=1` is unverified on the DeepSeek presets
evidence: `docs/deferred/open.md:11-14`, `docs/deferred/archive/2026-12.md:12-17`, `scripts/queue-runner/triage.ps1:1099`, `scripts/queue-runner/delivery.ps1:1682`, `.claude/agents/task-triage.md:5`, `docs/agent-changes/token-opt-followup.md:65-71`
action: after a week of `usage-model` data, verify the preset effect and trial on one label with a rework/turns/blocked quality gate
summary: reasoning is 57% of completion tokens (the `triage` label 86.8% thinking, `architect` 63.8%); the `triage` label runs `--agent task-architect` on sonnet, so disabling thinking there hits the architect's recovery reasoning, and it is unverified whether `CLAUDE_CODE_DISABLE_THINKING=1` affects the configured DeepSeek presets. After a week of `usage-model` data, confirm which models the labels run and whether the variable stops thinking on the preset, then trial on one label with a quality gate (rework rate, turns/task, blocked rate) and revert if quality drops.
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while closing the token-optimization follow-up (PR #993/#995).
- Observed: reasoning is 57% of completion tokens (12.31M of 21.47M in the 48h OpenRouter log); the `triage` label is 86.8% thinking and `architect` 63.8%. The `triage` label runs `--agent task-architect` on sonnet (not the `task-triage` subagent, which moved from haiku to sonnet in PR #995), so disabling thinking on the label would hit the architect's recovery reasoning. It is unverified whether `CLAUDE_CODE_DISABLE_THINKING=1` affects the configured DeepSeek presets at all.
- Expected: the analysis's reasoning trial — set `CLAUDE_CODE_DISABLE_THINKING=1` on `task-pr-watcher` and `task-triage` only (runner env), measure 7 days; keep only if quality/rework does not rise.
- Needed: after a week of `usage-model` data, confirm which models the `triage`/`pr-followup` labels actually run and whether `CLAUDE_CODE_DISABLE_THINKING=1` stops thinking on the configured preset; then trial on one label with a quality gate (rework rate, turns/task, blocked rate) and revert if quality drops. Do not disable architect thinking in recovery without a quality metric.
