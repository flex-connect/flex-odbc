# Token-optimization follow-up — open questions and remaining drafts

- Status: follow-up to PR #993 (2026-12-25). PR #993 landed the rules split,
  per-model usage logging, the one-shot PR watcher, and the `-q` test flags.
  This file records what remains open; the review nits and the brief trim are
  applied in the same follow-up PR.
- Scope: agent workflow, queue runner prompts, and operator-applied settings.

## Applied in this follow-up

- `scripts/queue-usage.ps1`: stale `<label>/<model>` comment removed; the
  model-only fallback counts one call per `usage-meta` line; self-test covers
  one and two invocations.
- `scripts/queue-runner/briefs.ps1`: the four architect briefs no longer tell
  the agent to read `.claude/agents/task-architect.md` (the runner already
  passes `--agent task-architect`); the normal brief keeps 20 timeline entries
  and a 40-line log tail; the recovery and repair briefs keep 40 timeline
  entries and an 80-line log tail; the recovery `defer` verdict names
  `docs/deferred/open.md`.
- `scripts/queue-runner/task-state.ps1` and `scripts/queue-runner.ps1`: the CI
  failure excerpt cap is 3000 characters and keeps the tail (the failing
  assertion lines) instead of the head.
- `scripts/queue-runner/triage.ps1` and `scripts/queue-runner.ps1`: the
  deferred block label and help text name `docs/deferred/open.md`.
- `docs/agent-changes/rules-split.md`: `wire-capabilities.md` is noted as also
  listing `proto/driver.proto` and `proto/connection.proto`.
- `.claude/agents/document-cartographer.md`: extra blank line removed.
- `.claude/agents/performance-cartographer.md`: stale
  `.claude/rules/wire-protocol.md` reference changed to `.claude/rules/wire-*.md`
  (folded from duplicate PR #994).
- `.claude/agents/task-triage.md`: `model: haiku` → `model: sonnet`; the
  `triage` queue label already runs `task-architect` on sonnet, and the
  first-pass diagnosis now reasons at the same tier. The role table in
  `docs/ai-assisted-development.md` is updated.
- `docs/agent-changes/bulk-operations-behavior-rule.md` and
  `column-detail-metadata-behavior-rule.md`: marked applied, attributed to PR
  #966 and the PR #993 split, and pointed at the split rule files.

## Applied in the low-risk follow-up (2026-12-26)

- `.claude/settings.json`: `env.CLAUDE_CODE_FILE_READ_MAX_OUTPUT_TOKENS=8000`,
  `skillOverrides` for the seven audit skills (`user-invocable-only`), and the
  PreToolUse `Read` hook entry for `read-guard.mjs`.
- `.claude/hooks/read-guard.mjs`: narrow PreToolUse `Read` guard that refuses
  whole-file reads of the large reference files (archive, baselines, queue
  tasks, queue-lanes, test specs) unless `offset`/`limit` is given.
- `CLAUDE.md`: `## Output style` section (answer first, concise reports).
- `.claude/agents/*.md` (22) and `.claude/skills/*/SKILL.md` (10): trimmed
  one-line descriptions.
- `.claude/agents/task-architect.md`, `task-tester.md`, and `task-triage.md`:
  `docs/deferred.md` → `docs/deferred/open.md`.

## Open questions

1. Cost model: is uncached $0.075/M, cached $0.0015/M, completion $0.30/M the
   right comparison basis given the Pareto/DeepInfra provider mix? Does the
   192K vs 160K compaction recommendation change when peak/fallback prices are
   included?
2. Large-prompt misses: 469 misses (31.6M uncached) are 32% of uncached input;
   87 provider switches, 123 after-compaction, 303 other. What explains the
   303 "other" misses, and what is the cheapest way to cut them?
3. Provider burst: is the 14:00 Pareto-to-DeepInfra burst rate limiting, or a
   preset/routing setting that keeps a session on one provider without losing
   fallback safety?
4. Reasoning: 57% of completion (12.31M; the `triage` label 86.8% thinking,
   `architect` 63.8%). The `triage` label runs `--agent task-architect`
   (sonnet), not the `task-triage` subagent, so the 86.8% is the architect's
   recovery thinking; `task-triage` was `model: haiku` and is now `sonnet` in
   this follow-up. Is disabling thinking on the `triage`/`pr-followup` labels
   the right first trial (it would hit the architect)? What quality metric
   gates it?
5. Rules split: is the current 11-file ODBC + 3-file wire partition the best
   split under the 15 KB budget, or would per-function rules or a rule index
   load less unrelated context?
6. Compaction: the simulation says 256K is cheapest at today's uncached rate
   and 192K is +4.7%. Does it miss compaction summary cost or cache-write
   pricing in a way that changes the ranking?
7. Output style: caveman-lite is expected to cut visible output ~20-30%
   (~3-4% of cost). Is that worth terser agent reports, and how should it be
   measured (rework rate, turns/task)?
8. Always-loaded context: are there other always-loaded items (plugin
   metadata, MCP, output styles) not covered by the analysis that could be
   trimmed?
9. Per-subagent usage: `claude -p` result JSON logs main-agent `usage` and
   per-model `modelUsage`; is `modelUsage` enough to split architect vs
   subagent, or does the runner need the subagent's own log lines?
10. Priorities: the goals conflict (60% volume cut vs >=95% hit vs <64K
    context). What is the priority order and the best sequence of changes?

## Remaining operator-applied drafts

These were drafted with the analysis and are not in PR #993, the follow-up PR,
or the low-risk follow-up:

- **User settings** (`~/.claude/settings.json`): `CLAUDE_CODE_DISABLE_FILE_MENTIONS=1`
  (shell/user/managed scope only; stops `@file` mentions bypassing the
  PreToolUse Read hook).
- **Compaction window** (`.claude/settings.local.json`): keep 256000 for now;
  the steps are 256000 -> 192000 -> 160000 -> 128000 -> 100000 (192000 is the
  recommended first step, 160000 only if ~94.3% hit is acceptable). Monitored
  as `DEF-2026-12-26-token-opt-compaction-window`.
- **Soft `maxTurns`**: optional cap on `task-coder` and `task-tester` only;
  verify the frontmatter key in the installed CLI first. Monitored as
  `DEF-2026-12-26-token-opt-soft-maxturns`.
- **Per-invocation reasoning**: `CLAUDE_CODE_DISABLE_THINKING=1` on the
  `triage` and `pr-followup` labels only; verify it stops thinking on the
  configured preset before measuring. Monitored as
  `DEF-2026-12-26-token-opt-per-invocation-reasoning`.
- **Provider routing**: check all four OpenRouter presets for the same
  `max_price`/`allow_fallbacks`; keep `max_price: {prompt: 0.1, completion: 0.5}`
  and `allow_fallbacks: true`.
- **Memory index**: trim the user-level `MEMORY.md` index (not a repo file).

## Monitored (deferred)

These wait for a week of per-model usage data or a CLI check; each is recorded
in `docs/deferred/open.md`:

- `DEF-2026-12-26-token-opt-compaction-window` — compaction window 256000 ->
  192000/160000 decision.
- `DEF-2026-12-26-token-opt-per-invocation-reasoning` —
  `CLAUDE_CODE_DISABLE_THINKING=1` trial on the `triage`/`pr-followup` labels.
- `DEF-2026-12-26-token-opt-soft-maxturns` — soft `maxTurns` cap on
  `task-coder`/`task-tester`.
- `DEF-2026-12-26-token-opt-usage-open-questions` — open questions 1-3, 9, 10.
