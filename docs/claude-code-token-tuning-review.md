# Review: `docs/claude-code-token-tuning.md`

Second opinion for the tuning doc's author. Reviewed against the
`flex-connect/flex-odbc` checkout, the agent frontmatter in `.claude/agents/`,
`scripts/queue-runner.ps1`, `.claude/settings.json`, and the per-machine
`.claude/settings.local.json` (the file the tuning doc could not see).
Nothing here has been applied.

## Summary for the author

- **The biggest correction:** the model-routing premise is wrong for this
  machine. Every model alias resolves to the same DeepSeek preset, so items 3
  and 10 are no-ops today, and the "models are split" statement in Part A is
  true only in frontmatter, not in what runs.
- **The biggest real win:** item 1 (make the architect/planner search
  `docs/deferred.md` instead of reading it whole).
- **The proposed caching fix is aimed at the wrong provider.** The log's 97%
  cache rate is already fine; if provider switching is the risk, pin the
  DeepSeek provider, not Anthropic.
- **Several counts are slightly off** (deferred open/resolved, number of
  references to update, remaining W variants). Details below.
- **`analyze_openrouter_log.py` is not in the repo**, so Part C cannot be
  re-run from a checkout. (Checked in on 2026-12-08 as
  `tools/analyze-openrouter-log.py`.)

## Verified facts

| Claim in the doc | Result |
|---|---|
| `docs/deferred.md` 176 KB | 176,402 bytes / 2,567 lines; 161 items: **100 open, 63 resolved** (doc said 98 / ~55) |
| `DEVELOPMENT.md` 56 KB | 56,192 bytes |
| `docs/roadmap.md` 52 KB | 51,759 bytes |
| `docs/conformance-matrix.md` 47 KB | 46,955 bytes |
| `.claude/rules/odbc-behavior.md` 37 KB / 535 lines | 37,478 bytes / 532 lines |
| `CLAUDE.md` 15 KB | 15,284 bytes / 229 lines |
| Architect and planner read `deferred.md` whole | Confirmed: `task-architect.md:13-14`, `queue-planner.md:12`; only the tester skill searches (`SKILL.md:102`) |
| Runner passes no model/format/turns | Confirmed: `scripts/queue-runner.ps1:386` passes only `-p`, the brief, `--permission-mode acceptEdits` |
| No `effort` / `maxTurns` on any agent | Confirmed on all seven agents |
| `.claude/settings.json` has no `env` block | Confirmed |
| Models are split (tester haiku, coder sonnet, reviewer opus) | **Frontmatter only.** See the settings mapping below |
| `analyze_openrouter_log.py` | Not present at review time; checked in 2026-12-08 as `tools/analyze-openrouter-log.py` |

### What `.claude/settings.local.json` actually sets

Token-relevant entries (the file is per-machine and git-ignored):

```json
{
  "model": "opus",
  "env": {
    "ANTHROPIC_BASE_URL": "https://openrouter.ai/api",
    "ANTHROPIC_DEFAULT_SONNET_MODEL": "@preset/deepseek-sweet-spot[1m]",
    "ANTHROPIC_DEFAULT_OPUS_MODEL": "@preset/deepseek-sweet-spot[1m]",
    "ANTHROPIC_DEFAULT_HAIKU_MODEL": "@preset/deepseek-sweet-spot",
    "CLAUDE_CODE_SUBAGENT_MODEL": "@preset/deepseek-sweet-spot",
    "CLAUDE_AUTOCOMPACT_PCT_OVERRIDE": "25",
    "CLAUDE_CODE_AUTO_MODE_SERVER": "0"
  }
}
```

Consequences:

- Sonnet and Opus both resolve to `@preset/deepseek-sweet-spot[1m]`; Haiku and
  the subagent default resolve to `@preset/deepseek-sweet-spot`. Every
  `model:` line in `.claude/agents/*.md` is therefore decorative today.
- No `DISABLE_PROMPT_CACHING*` variable is set.
- Auto-compact is already set to 25%, so the doc's "new item 4" is partly
  already configured; the remaining action is `/clear` between interactive
  tasks.

## Item-by-item

### 1. Architect/planner read only the needed part of `deferred.md` — **Agree**

Confirmed the whole-file wording in both agent files, and the tester skill
already uses the search pattern. Add "grep the function name and the phase
name", keep "never read it whole". Lowest risk, largest single saving.

### 2. Split `deferred.md` open vs resolved — **Agree, with corrections**

Counts are 100 open / 63 resolved. There are **8** references in `.claude/` and
`CLAUDE.md` (not 5): `queue-planner:12`, `task-architect:14,41`,
`SKILL.md:27,83,102`, `CLAUDE.md:123,171`, plus many docs. Do this after item 1;
it is a large docs-only diff and item 1 captures most of the benefit.

### 3. Pin the architect to a cheaper model — **Disagree today / change to defer**

There is no cheaper model to pin: all aliases resolve to the same DeepSeek
preset. The frontmatter also does not govern the top-level `claude -p` process
(the doc notes this). `--model` in the runner is the right lever once the
presets point at different models. The "Opus for ADR/wire tasks" rule is good
then.

### 4. Runner logging (`--output-format json`, `--model`, headers) — **Agree as instrumentation; change the risk**

`--output-format json` changes stdout, and the runner uses stdout for
`Write-Tail`, `Write-ProcessOutput`, and `$result.Stdout`. Parse `.result` for
the tail and log the JSON separately. Custom headers are unverified on
OpenRouter; do not depend on them. Do this before model/effort changes so the
other items can be measured.

### 5. Check prompt caching through OpenRouter — **Agree on checking; change the fix**

The log already shows 97% cache and the settings contain no
`DISABLE_PROMPT_CACHING*`. The proposed `provider.order: ["anthropic"]` is wrong
here: the model is `deepseek/deepseek-v4.1-flash` via
`@preset/deepseek-sweet-spot`.

The preset's designated version 24 (2026-12-07 03:24 UTC) already restricts
routing: `only`/`order` are `pareto-inference/fp8`, `cohere/fp8`, and
`tenstorrent/fp8`, with `allow_fallbacks: true`. Per the OpenRouter schema,
`only` is the allowlist and `allow_fallbacks` chooses the next provider
*within* it; the wider provider mix in the log (ambient, sail-research,
coreweave, wafer, relace) is historical, from earlier preset versions. Keep the
three-provider `only` list and `allow_fallbacks: true` for availability; set
`allow_fallbacks: false` only for a hard pin to `pareto-inference`, accepting
upstream errors when it is unavailable.

### 6. Five-minute cache gaps / `ENABLE_PROMPT_CACHING_1H` — **Agree, conditional**

Measure gaps first; `test.ps1` can exceed five minutes. One-hour writes cost 2x,
so it pays only if cold restarts are frequent. Provider stickiness interacts
with this.

### 7. Split `odbc-behavior.md` — **Agree in principle; change the path analysis**

Current auto-load paths are only `sdk/src/odbc/**`, `test-harness/**`,
`docs/test-specs/**`, `tools/sqlserver-baseline/**`. The proposed
`setup-and-queue.md` paths (`sdk/src/setup_engine/**`, `scripts/**`, `setup/**`) are
**not** in the current set, so those notes load only incidentally today; a split
must add those paths deliberately. `test-harness/**` is in both rules
(`odbc-behavior` and `wire-protocol`), so a harness read loads about 11k tokens.
Move text verbatim, keep an index, and update the "do not Read separately" line.

### 8. Shrink `CLAUDE.md` — **Agree with caution; change the estimate**

15.3 KB total; moving roles/queue text saves roughly half, about 2k tokens per
agent per turn. The `omitClaudeMd` behavior is ambiguous in the docs and
untested here. Keep one-line pointers and test on one agent. Do this after items
1 and 7.

### 9. Add `maxTurns` / `effort` — **Agree with caveats**

`maxTurns` is the useful one; pick from the log's p90 and set it high first.
`effort` is a Claude-model control and may be ignored by the DeepSeek preset, so
test before relying on it. `MAX_THINKING_TOKENS` is moot on this setup.

### 10. Route the reviewer by risk — **Disagree today / defer**

Same reason as item 3: `opus` and `sonnet` are the same preset, and
`CLAUDE_CODE_SUBAGENT_MODEL` also forces the preset. Once distinct presets
exist, use spawn-time model for `proto/`, `ipc/`, `unsafe`, and ADR tasks. Pair
with item 3.

### 11. Keep tests/tool output short — **Agree with changes**

No `BASH_MAX_OUTPUT_LENGTH` / `bashOutputMaxChars` is set. The repo's agents
mostly use the **PowerShell** tool, which has its own 30k-character truncation;
the Bash cap only helps Bash calls. `test.ps1` is already quiet. Try 12k and
verify the setting name on the installed version; Rust compiler errors are at
the top, so watch that the cap does not cut the real error.

### 12. Group cheap W wrappers — **Disagree / skip**

The wide W-list is essentially complete; the only new wide form is
`SQLSpecialColumnsW`, already a separate task. Grouping would break D18 and the
fixture/PR discipline for no remaining work.

### 13. Low-value list

- `CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS=1` — **agree, optional**; small, low risk.
- Auto-compact override — **already set** (`CLAUDE_AUTOCOMPACT_PCT_OVERRIDE=25`).
  The 952k session predates or bypassed it; prefer `/clear` between interactive
  tasks over adding more overrides.
- `CLAUDE_CODE_MAX_OUTPUT_TOKENS` — **change**: the log's four 2,112-token limit
  hits (three retries of one prompt) argue for a modest raise; item 13's "skip"
  contradicts the log section's new item 6.
- `ANTHROPIC_SMALL_FAST_MODEL` deprecated — **agree**; the Haiku alias is set.
- Do not move all agents to Haiku — **agree**.

### New items in the log section

- **New 4 (interactive `/compact`/`/clear`)** — **agree**; 25% auto-compact is
  already configured, so the actionable part is `/clear` between tasks.
- **New 5 (lower reasoning effort for tester/coder)** — **change**: 63% of
  output is reasoning, but the DeepSeek preset may ignore Claude's `effort`.
  Tune the provider's reasoning parameter if it exposes one; do not weaken the
  tester's spec quality.
- **New 6 (raise output cap)** — **agree** with the item 11 test; a modest raise
  should remove the retry loop.

## Apply order, smallest risk first

1. **Item 1** — deferred search in `task-architect.md` / `queue-planner.md`.
   Tiny edit, low risk, biggest single saving.
2. **Item 11 + new 6** — output caps in `settings.local.json` / `test.ps1`.
   Settings-only, low risk, measurable.
3. **Item 13a** — `CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS=1`. Optional, low risk.
4. **Item 5** — pin the DeepSeek provider in the preset. Routing-only, low risk;
   cache is already 97%.
5. **New 4** — `/clear` between interactive tasks (habit; the 25% override is
   already set).
6. **Item 4** — runner JSON logging. Medium risk (stdout shape), but it measures
   everything after this point.
7. **Item 2** — split `deferred.md`. Low risk, large docs diff; after item 1.
8. **Item 8** — shrink `CLAUDE.md`. Medium risk; keep pointers, test on one
   agent.
9. **Item 7** — split `odbc-behavior.md`. Medium risk; add the missing paths
   deliberately.
10. **Item 9** — `maxTurns` (and `effort` only if the preset honors it). Medium
    risk.
11. **Item 6** — one-hour cache TTL, only if measured gaps justify the 2x write
    cost.
12. **Items 3 + 10** — model routing. No-op until distinct presets exist; then
    apply together.
13. **Item 12** — skip; the W-list is complete.

## Things that could not be verified here

- The OpenRouter CSV numbers (766M prompt tokens, 97% cache, provider split,
  2,112-token output-limit hits). These come from the author's log export.
- Whether `effort` or a reasoning parameter is honored by the
  `@preset/deepseek-sweet-spot` route.
- Whether custom `ANTHROPIC_CUSTOM_HEADERS` survive into the OpenRouter export.
- `analyze_openrouter_log.py` (not in the repository at review time; checked
  in 2026-12-08 as `tools/analyze-openrouter-log.py`).
