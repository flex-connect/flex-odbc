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
   Answer (2027-01-01): Not exactly, but close in shape. Since Dec 26 the
   DeepSeek prompt share is Pareto 82.3%, Morph 10.8%, Cohere 4.8%, DeepInfra
   2.1% (OpenRouter activity, UTC). The old $0.075/$0.0015/$0.30 basis matches
   Pareto's old off-peak price. Pareto, DeepInfra, and Cohere billed at list
   price; Morph billed about 37% of its list price. Pareto's current prices
   ($0.0549 uncached, $0.001098 cached, $0.2196 completion per M) keep the
   same ratios as the old basis, so 256K stays cheapest. 192K and 160K still
   cost more. Peak prices scale all three parts, and fallback providers are a
   small share, so the 192K vs 160K answer does not change. WFL101 kept
   256000 (PR #1230).
2. Large-prompt misses: 469 misses (31.6M uncached) are 32% of uncached input;
   87 provider switches, 123 after-compaction, 303 other. What explains the
   303 "other" misses, and what is the cheapest way to cut them?
   Answer (2027-01-01): Redone from Claude Code transcripts, grouped by
   session and agent. Dec 26-Jan 1: 599 large-prompt misses, 46.8M uncached,
   25.6% of uncached input. Split: other 239 (20.1M), idle gap > 5 min 150
   (17.7M), after compaction/drop 140 (4.6M), first request in track 51
   (1.9M), provider switch 19 (2.6M). Dec 18-24 for comparison: 1,410 misses,
   82.2M; other 821, gap 84, after compaction 351, provider switch 89, first
   65.
   The "other" misses after Dec 26 are mostly one-turn drops to the static
   prefix: 96 main-agent misses (10.3M) kept only ~14K or ~20K cached tokens,
   and the next request hit again. Likely cause: a mid-session change in the
   system prompt, tool list, or context (inferred). Full misses (cached < 3K):
   75, about 7.1M. Subagent starts: about 60, about 1.5M, down from about
   480 before. Idle gaps over 5 min are now the second largest bucket
   (median gap 22 min); the 5-minute prompt cache expires while the session
   waits.
   Cheapest fix: cut idle gaps over 5 minutes (runner waits for CI; avoid
   long pauses), then keep the prompt prefix stable within a session. Up to
   about 3% of spend (inferred). Provider-switch misses are already small.
3. Provider burst: is the 14:00 Pareto-to-DeepInfra burst rate limiting, or a
   preset/routing setting that keeps a session on one provider without losing
   fallback safety?
   Answer (2027-01-01): After the Dec 26 change (order removed, sort: price),
   provider switches inside a session dropped. Dec 18-24: 195 switches in 568
   sessions, 2.11 per 1,000 request pairs. Dec 26-Jan 1: 27 switches in 541
   sessions, 0.45 per 1,000 pairs. Before, most switches were Pareto <->
   DeepInfra; after, mostly Pareto <-> Cohere or Morph. This fits sticky
   routing working again (inferred; other changes landed at the same time).
   On the 429s: the Dec 24 generation details show 46 Pareto responses with
   status 429, each followed by DeepInfra 200 in the same request. Those were
   provider rate limits handled by fallback. Credit and key limits look
   different: "API Error: 402 This request requires more credits" and
   "API Error: 403 Key limit exceeded", and they stop the request. So the
   data can tell them apart when provider_responses is recorded. For Dec 24
   the 429s were not credit-limit errors. There is no per-request status
   data after Dec 26.
4. Reasoning: 57% of completion (12.31M; the `triage` label 86.8% thinking,
   `architect` 63.8%). The `triage` label runs `--agent task-architect`
   (sonnet), not the `task-triage` subagent, so the 86.8% is the architect's
   recovery thinking; `task-triage` was `model: haiku` and is now `sonnet` in
   this follow-up. Is disabling thinking on the `triage`/`pr-followup` labels
   the right first trial (it would hit the architect)? What quality metric
   gates it?
   Answer (2027-01-01): Close the trial. Thinking on triage and pr-followup
   is about $0.07/day. The env var only omits the `thinking` param while the
   standard preset sets reasoning medium, so thinking most likely stays on.
   Scripting those runs targets about $0.25/day.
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
   Answer (2027-01-01): modelUsage is not enough for a role split. It splits
   by preset. deepseek-quick is mostly task-coder, task-tester, and
   task-pr-watcher. deepseek-standard mixes the main agent (architect) with
   task-reviewer. Dec 28-31 transcript share of prompt tokens: main agent
   69.1%, coder 14.4%, reviewer 8.5%, tester 5.3%, others under 3%. For a
   true role split, read the subagent transcripts (each .meta.json has
   agentType), or have the runner log per-subagent usage.
   usage total counts only the main agent: 1,064M prompt tokens vs 3,298M in
   usage-model for Dec 28-31. Use usage-model for reports.
10. Priorities: the goals conflict (60% volume cut vs >=95% hit vs <64K
    context). What is the priority order and the best sequence of changes?
   Answer (2027-01-01): Priority order: (1) cost, with cache hit >= 95%;
   (2) prompt volume, by fewer turns and less repeated work, not by more
   compaction; (3) context under 64K last. Keep 256K.
   Next changes (savings inferred):
   1. Lane-only permissions and runner-created branches: 16.5% of shell
      calls were refused. Saves 1-3 min per task.
   2. One owner for the full gate, reuse by content, runner runs long gates.
      Saves 3-5 min per task.
   3. Runner does bookkeeping; short path for maintenance tasks. The main
      agent is ~69% of prompt tokens. Saves 15-30% of tokens.
   4. Scripted triage for known guard errors; runner calls pr-state.ps1
      instead of follow-up agents. Saves 3-5% of tokens.
   5. Cut idle gaps over 5 minutes and keep the prompt prefix stable. Up to
      about 3% of spend.
   Also fix usage totals (use usage-model) so later measurements are honest.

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
