# Claude Code token tuning for flex-odbc

Repo checked: `flex-connect/flex-odbc` at `main` (`e3a24fa`, Dec 7 2026).
Written for Song. Simple words on purpose.

## What the OpenRouter log shows (Dec 7, 2026, 5:01 AM to 6:58 PM ET)

- 6,047 calls in one day. Total cost: **$4.27**.
- The Dec 7 log showed one model only: `deepseek/deepseek-v4.1-flash`, so the Opus/Sonnet/Haiku lines in the agent files did nothing then. The frontmatter is now tiered: `task-tester`, `task-coder`, `task-triage` = `sonnet`; `task-architect`, `task-reviewer`, the six `*-evaluator` agents = `opus`; the six `*-cartographer` agents, `task-pr-watcher`, `queue-planner` = `haiku`. The aliases map to the operator's presets.
- Prompt tokens: **766M**. Cached: 742M (**97%**). Uncached: 24M. Output: 4.6M, and 63% of that is reasoning.
- Cost is low because the model is cheap and the cache works. The real problem is volume: each step re-sends a big context.
- A session starts at about **22k tokens** (system prompt, tools, `CLAUDE.md`, agent list).
- The median call sends **97k tokens**. p90 is 236k. Max is 952k.
- Calls over 100k tokens make up **60% of cost**. Calls over 150k make up 39%.
- Each queue session (`sdk-cli`, 27 sessions) makes about 176 calls. The median output is only 298 tokens. So there are many small steps, and each one re-sends about 100k tokens.
- One interactive session (`cli`) grew to 952k tokens. It made 171 calls over 500k, about 10% of the day's cost, and it never got compacted.
- Two providers served the calls: Pareto Inference (4,748) and Cohere (1,299). A switch between providers loses the cache. 62 calls over 50k tokens had less than half their prompt cached.
- 4 calls hit the output limit at 2,112 tokens. Three of them were the same prompt sent again.

### What this changes in the list below

1. **Fewer steps and a smaller context is the main lever.** Cost tracks steps times context size. Items 1, 2, 7, 8, 9 and 11 matter most.
2. **Item 3 (cheaper architect model) and item 10 (reviewer routing) are now addressed by the tiered frontmatter**, subject to the operator's alias mapping. The Dec 7 log showed one model only; the frontmatter now tiers the roles.
3. **Item 5 (caching) works already, at 97%.** Just pin one provider in OpenRouter (provider order, `allow_fallbacks: false`) so the cache stays warm.
4. **New item:** in interactive sessions, run `/compact` or `/clear` between tasks. Or lower the auto-compact point. The 952k session shows that auto-compact did not fire.
5. **New item:** turn down reasoning effort for the tester and coder. Reasoning is 63% of output.
6. **New item:** raise the output cap a little (`CLAUDE_CODE_MAX_OUTPUT_TOKENS`), so long answers don't hit the limit and retry.
7. **If you move to Claude:** at Sonnet list prices this same day would cost roughly $350 or more. That is my estimate (742M cached × $0.30/M + 24M × $3/M + 4.6M × $15/M). Do the cuts before you switch.


## Part A. What the repo does today

Good news first. Much is already tuned:
- Agents are told to search big files, not read them whole.
- Tests run quiet (`cargo test -q`).
- The reviewer runs the full gate once.
- Each task starts a fresh `claude -p`, so context resets.
- Models are split: tester = sonnet, coder = sonnet, reviewer = opus, architect = opus, cartographers = haiku, evaluators = opus, queue-planner = haiku, task-pr-watcher = haiku, task-triage = sonnet.
- Reports are capped at 40 lines.

So the big wins are not "more rules". They are the few places that still load
a lot of text, and the model routing.

### File sizes that go into context

| File | Size | Est. tokens | Who loads it |
|---|---|---|---|
| `docs/deferred.md` | 176 KB | ~44k | architect and planner are told to read it |
| `DEVELOPMENT.md` | 56 KB | ~14k | only if an agent opens it |
| `docs/roadmap.md` | 52 KB | ~13k | agents told to search a heading |
| `docs/conformance-matrix.md` | 47 KB | ~12k | evaluator |
| `.claude/rules/odbc-behavior.md` | 37 KB | ~9k | auto-loads when any file under `sdk/src/odbc/**`, `test-harness/**`, `docs/test-specs/**`, `tools/sqlserver-baseline/**` is read |
| `CLAUDE.md` | 15 KB | ~4k | every session and (see note) every subagent |
| `.claude/rules/wire-protocol.md` | 7 KB | ~1.7k | auto-loads for `proto/`, `sdk/src/ipc/`, `samples/`, `test-harness/` |
| `test-data/expected/function-baselines.json` | 3.2 MB | ~800k | must never be read whole (rules already say so) |

Facts found:
1. `task-architect.md` says: "Start by reading `CLAUDE.md`, the roadmap
   section..., the queue record, and `docs/deferred.md`." That reads like a
   **whole-file read of 176 KB** at the start of every task. `queue-planner.md`
   says the same. Only the tester skill says "search `docs/deferred.md` for this
   function".
2. `docs/deferred.md` has 161 items. 98 are `open`, about 55 are resolved (many
   spelled `resolved (...)`). Open items are ~101 KB. Resolved items are ~50 KB.
   So about 30% of the file is dead weight for every reader.
3. `odbc-behavior.md` is one long file with a bullet per function (about 535
   lines). It is path-scoped, but the paths are wide. A tester working on
   `SQLTables` still loads the notes for `SQLBindParameter`, setup engine, task
   queue tooling, etc. Whole file ≈ 9k tokens, and it **stays in context for
   every later turn** of that agent.
4. `test-harness/**` is in both rule files' paths. An agent that touches the
   harness loads both rules (~11k tokens).
5. `scripts/queue-runner.ps1` starts Claude as:
   `claude -p <brief> --permission-mode acceptEdits`. No `--output-format`, no
   `--max-turns`, no `--model`, no env pinning. It does not save token counts.
6. No `effort` and no `maxTurns` set on any agent.
7. `.claude/settings.json` has no `env` block. Model pinning is said to live in
   the git-ignored `.claude/settings.local.json`, which I cannot see. I cannot
   tell which models the queue really uses. The log will show it.
8. `task-reviewer` is `opus`. `architecture-evaluator` is `opus`. The
   `task-architect` has `model: opus`. Since `claude -p` starts it, that is
   whatever `model` is in your settings (the DEVELOPMENT.md example uses
   `"model": "opus"`). The architect only orchestrates. It does not need Opus
   (a tuning suggestion, not the current setting).

---

## Part B. Changes, best first

Format for each: Evidence, File, Saving (estimate), Risk.
"Log check" says what to confirm in the CSV before you spend time.

### 1. Make the architect read only the needed part of `deferred.md`
- **Evidence:** `task-architect.md` line 13-14 and `queue-planner.md` line 12.
  176 KB ≈ 44k tokens. That cost is paid once as new input, then re-sent on
  every later turn of that architect run (cheap if cache works, full price if it
  does not).
- **Log check:** first request of each architect burst should have a prompt jump
  of ~40k+ tokens. Look at the prompt size of the first 3 calls in a burst.
- **File:** `.claude/agents/task-architect.md`, `.claude/agents/queue-planner.md`.
- **Change:** replace the text with:
  ```
  Start by reading `CLAUDE.md`, the roadmap section for the task's phase (search
  the heading), and the queue record. Search `docs/deferred.md` for the task's
  function name and for `PENDING_REPLAY`. Read only the matching `###` items
  (Grep, then Read with offset and limit). Never read it whole.
  ```
- **Saving (estimate):** up to ~40k input tokens per task, plus ~40k per later
  turn that would carry it. Likely the biggest single item in the architect run.
- **Risk:** low. The tester skill already works this way. An item filed under
  another function name could be missed. Fix: grep the function name and the
  phase name both.

### 2. Split `deferred.md`: open items vs. resolved archive
- **Evidence:** 98 open (~101 KB), ~55 resolved (~50 KB).
- **File:** `docs/deferred.md` (keep open items) and new
  `docs/deferred-resolved.md` (archive). Optional next step: one file per
  function.
- **Saving (estimate):** about 30% less text when anything does read it. Also
  makes grep results cleaner.
- **Risk:** low. Keep the same `###` item format so tooling and habits stay.
  Update the 5 places that name `docs/deferred.md`.

### 3. Pin the architect to a cheaper model
- **Evidence:** no `model:` in `task-architect.md`. Its job is: read the queue,
  spawn 3 agents, run git, run the gate, checkpoint. Its context grows large
  because it holds all agent reports and the gate output.
- **Log check:** find the Opus calls. If Opus is a big cost share, split by
  burst position. The first and last calls of a burst are the architect.
- **File:** `.claude/agents/task-architect.md` frontmatter. Note: the runner
  starts it by brief ("Read ... and follow it"), not `--agent`, so the
  frontmatter may not apply to the top-level process. To pin it, add
  `--model sonnet` to the runner's `claude -p` args (next item).
- **Saving (estimate):** Opus costs several times Sonnet per token (check the
  per-model prices in the CSV: cost ÷ tokens). If the architect is on Opus
  today, this can cut its cost by a large fraction. Real number needs the log.
- **Risk:** low to medium. The architect makes no code. But it settles
  "protocol/spine shape" and writes ADRs. Use Sonnet for normal tasks and Opus
  only when the task record is marked `adr` or `wire`.

### 4. Edit the runner to set model, turns, and to log cost
- **Evidence:** `Invoke-Claude` in `scripts/queue-runner.ps1` (~line 382) passes
  only `-p`, the brief, `--permission-mode acceptEdits`.
- **File:** `scripts/queue-runner.ps1`.
- **Change:** add `--output-format json` and `--model`. Write stdout to
  `.local/queue/logs/<task>-<attempt>.json`. The JSON result carries usage and
  cost for the whole run (verify field names on your Claude Code version; I
  did not run it). Example for the arg list:
  ```powershell
  foreach ($arg in @('-p', $Brief, '--permission-mode', 'acceptEdits',
                     '--model', $ArchitectModel,
                     '--output-format', 'json')) { $psi.ArgumentList.Add($arg) }
  ```
  Also set a request header so OpenRouter rows can be matched to tasks. Docs
  list `ANTHROPIC_CUSTOM_HEADERS` (`Name: Value`, newline-separated, v2.1.227+).
  Set it per task in `$psi.Environment`. Whether OpenRouter keeps custom headers
  in the CSV is **not verified**. OpenRouter documents `x-session-id` for sticky
  routing; the CSV may not show it.
- **Saving (estimate):** none directly. It lets you prove every other item.
- **Risk:** `--output-format json` changes stdout shape. `Write-Tail` and
  `Write-ProcessOutput` print stdout, so check that they still work.

### 5. Check that prompt caching really works through OpenRouter (do this first)
- **Facts (from OpenRouter docs):**
  - Anthropic caching on OpenRouter uses `cache_control`. Reads cost 0.1x, 5-min
    writes 1.25x, 1-hour writes 2x of input price.
  - OpenRouter says Claude Code is "only guaranteed to work with the Anthropic
    first-party provider". Other hosts for the same model may not give cache
    hits. OpenRouter's fix: a Preset with `provider.order: ["anthropic"]`, and
    use it in the model override, like
    `ANTHROPIC_DEFAULT_SONNET_MODEL="@preset/claude-code"`.
  - Sticky routing keeps the same provider for 60 min of use, but not when you
    set `provider.order` by hand.
  - Usage shows `cached_tokens` (read) and `cache_write_tokens`.
- **Log check:** per model, cache read tokens ÷ prompt tokens. For an agent loop
  it should be high (80%+ is typical to expect; this is my expectation, not a
  vendor number). If it is near 0, this is the number one problem, bigger than
  any file split. Also check the provider column: if providers differ across
  calls of one burst, the cache is being lost.
- **File:** `.claude/settings.local.json` (per machine). Do not set
  `DISABLE_PROMPT_CACHING*`. Confirm none of `DISABLE_PROMPT_CACHING`,
  `_HAIKU`, `_SONNET`, `_OPUS` is set in your shell or settings.
- **Change (only if the log shows misses or mixed providers):** create an
  OpenRouter preset that pins Anthropic, then:
  ```json
  {
    "env": {
      "ANTHROPIC_DEFAULT_HAIKU_MODEL":  "@preset/claude-code-haiku",
      "ANTHROPIC_DEFAULT_SONNET_MODEL": "@preset/claude-code-sonnet",
      "ANTHROPIC_DEFAULT_OPUS_MODEL":   "@preset/claude-code-opus"
    }
  }
  ```
  (One preset per model slug is my guess at the setup. Check OpenRouter docs.)
- **Saving (estimate):** unknown until the ratio is read. If cache is off, it
  could be the biggest saving, since cache reads are 0.1x.
- **Risk:** low. Only routing changes.

### 6. Do not let calls go cold: 5-minute cache gaps
- **Evidence:** default cache life is 5 minutes. Slow test runs (`.\scripts\test.ps1`
  builds a release DLL and runs tiers) and long subagent runs can leave gaps
  longer than 5 minutes inside one agent loop. Then the whole prefix is written
  again at 1.25x.
- **Log check:** the script prints "gaps > 300s". Look for large cache-write
  tokens right after long gaps.
- **Change (only if gaps hurt):** Claude Code docs list
  `ENABLE_PROMPT_CACHING_1H=1` (v2.1.242+). It makes writes cost 2x instead of
  1.25x, so it pays only if cold restarts happen often. I did not check whether
  OpenRouter passes the 1h TTL for Claude Code; OpenRouter docs say
  `"ttl": "1h"` is supported.
- **Saving (estimate):** depends on the log.
- **Risk:** can cost more if gaps are rare.

### 7. Split `odbc-behavior.md` into per-area rule files
- **Evidence:** 37 KB, 535 lines, one file. Auto-loads for any read under four
  wide paths. Sections inside it include setup engine, task queue tooling,
  config, DM compatibility. Code under `sdk/src/odbc/**` rarely needs the setup
  or queue notes.
- **File:** `.claude/rules/odbc-behavior.md` → for example:
  - `odbc-core.md` (connect, exec, fetch, free: `sdk/src/odbc/ffi/statement.rs` etc.)
  - `odbc-catalog.md` (Tables, Columns, PrimaryKeys, GetInfo, GetTypeInfo)
  - `odbc-bind.md` (BindCol, BindParameter, GetData, conversions: `sdk/src/odbc/convert/**`, `parameters.rs`)
  - `odbc-descriptors.md` (`descriptor.rs`)
  - `setup-and-queue.md` (path: `sdk/src/setup_engine/**`, `scripts/**`, `setup/**`)
  Each file gets its own `paths:` list. Keep a short common top section.
- **Saving (estimate):** each agent loads roughly 30-60% of today's 9k tokens
  instead of all, because path scope is by directory not by function. About
  3-5k tokens per agent per turn. Over ~3 agents with ~30-60 turns each, that
  adds up. Real value depends on cache ratio: with cache working, the saving is
  about 10% of that on cached turns.
- **Risk:** medium. The rules are strict behavior notes. A split can hide a
  needed rule. Mitigation: move text verbatim, add a one-line index in
  `CLAUDE.md`, and keep tests as the gate. `test-harness/**` and
  `docs/test-specs/**` paths need the catalog and bind files too, because the
  tester works there for any function. Scope by function name is not possible
  with path globs, so a tester will still load several files.
- **Note:** `CLAUDE.md` says "do not Read that file separately". Keep that
  line, updated.

### 8. Shrink `CLAUDE.md` (15 KB)
- **Evidence:** loaded for the architect and (per the docs) project CLAUDE.md
  files still load for subagents. The Claude Code docs have an `omitClaudeMd`
  agent field, but the same page also says CLAUDE.md "still load[s]... even when
  the agent's definition sets omitClaudeMd" in one passage. The docs are
  unclear. Test it on one agent and check the first request's prompt size in
  the log.
- **File:** `CLAUDE.md`. Move queue and role-flow text (the roles, sequencing, and
  task-queue sections) into a file only the architect and planner read, for
  example `docs/queue-rules.md`. Keep: build/test commands, invariants, spec
  precedence.
- **Saving (estimate):** ~1.5-2k tokens per agent, per turn. Small per call;
  larger over a long run. Lower priority than 1, 3, 5.
- **Risk:** medium. Agents follow rules in CLAUDE.md. Moving the role rules out
  can change behavior. Keep one-line pointers.

### 9. Add `maxTurns` and `effort` to agents
- **Evidence:** the docs list `maxTurns`, `effort`, and `autoCompactWindow` as
  agent frontmatter fields. None is set. A stuck coder loop can burn many turns,
  each re-sending the full context.
- **Log check:** find bursts with very many calls on one model, or repeated
  similar calls. Cost per task outlier = a runaway loop.
- **File:** `.claude/agents/task-coder.md`, `task-tester.md`, `task-reviewer.md`.
  Example for the reviewer:
  ```yaml
  ---
  name: task-reviewer
  model: sonnet        # opus only for wire or guarded-rule changes (see item 10)
  effort: medium
  maxTurns: 60
  ---
  ```
  Pick `maxTurns` from the p90 of calls per agent in the log, not from a guess.
- **Saving (estimate):** removes only the tail: the worst runaway runs.
- **Risk:** medium. A cap can stop a good run partway. The docs say the output
  is marked partial and can be resumed. Set it high at first.
- **Check:** MAX_THINKING_TOKENS has no effect on newer models (the docs say
  Sonnet 5+ and Opus 4.7+ always reason adaptively). On those, control thinking
  with `effort` / `CLAUDE_CODE_EFFORT_LEVEL`, not `MAX_THINKING_TOKENS`.

### 10. Route the reviewer by risk (Opus only when needed)
- **Evidence:** `task-reviewer.md` is `opus` for every function. Its job:
  verify fixture-before-code, no baseline edits, scenario replay, fetch the
  Microsoft page itself, run the gate once. Most of that is checklist work.
- **Log check:** Opus share of cost. If Opus is under ~15% of cost, skip this.
- **File:** `task-reviewer.md` (`model: sonnet`), plus a rule in
  `task-architect.md`: "For a task that touches `proto/`, `sdk/src/ipc/`, or
  an ADR, spawn the reviewer with `model: opus`." The docs say a spawn-time model
  beats the agent's `model`.
- **Saving (estimate):** large on the reviewer's share, if Opus is much dearer
  than Sonnet. Needs log.
- **Risk:** medium. This is your last quality gate. Keep Opus for wire format,
  `unsafe` code, and handle/lock rules. Spot check 5 Sonnet reviews against what
  Opus found before and after.

### 11. Keep tests and tool output short
- **Evidence:** CLAUDE.md already tells agents to use `-q`. `BASH_MAX_OUTPUT_LENGTH`
  default is 30000 characters (≈7.5k tokens) per Bash result.
- **File:** `.claude/settings.local.json`:
  ```json
  { "env": { "BASH_MAX_OUTPUT_LENGTH": "12000" } }
  ```
  (The docs also mention a `bashOutputMaxChars` setting that wins over this
  variable. Check which your version uses.) Make `scripts/test.ps1` print
  failures and a one-block summary only.
- **Log check:** big jumps in prompt size right after a test call (a jump of
  >5k tokens between two calls in a burst).
- **Saving (estimate):** small per failure, adds up when a build fails with
  long output. It also keeps the failure in context only once.
- **Risk:** low to medium. Too small a cap can cut the real error. Compiler
  errors are at the top for Rust; keep 12k and see.

### 12. Group the cheap wrapper tasks (needs your OK)
- **Evidence:** D18 says one function per task. A `SQLxxxW` wrapper over an
  existing function pays full setup: fresh session, CLAUDE.md, rules, deferred
  search, tester, coder, reviewer.
- **File:** `docs/roadmap.md` (D18) and `.claude/agents/queue-planner.md`.
- **Saving (estimate):** one setup cost per grouped pair. 16 W variants are done; the remaining W variants are Phase 5 in `docs/roadmap.md`.
- **Risk:** medium. It breaks one-function-per-PR review. Only group pure
  wrappers.

### 13. Low value, listed so you can skip them
- `CLAUDE_CODE_DISABLE_GIT_INSTRUCTIONS=1`: removes built-in git workflow text
  and status snapshot (docs). Your agents use their own git rules in the brief.
  Small saving. Risk: low.
- `CLAUDE_AUTOCOMPACT_PCT_OVERRIDE` / `CLAUDE_CODE_AUTO_COMPACT_WINDOW`: compact
  earlier. Cuts the size re-sent each turn, but compaction itself costs a
  summary call and can lose detail. Only use if the log shows many >100k calls.
- `CLAUDE_CODE_MAX_OUTPUT_TOKENS`: caps output only. Output tokens are likely a
  small share of agent loops. Skip unless the log shows large completions.
- `ANTHROPIC_SMALL_FAST_MODEL`: **deprecated**. Use
  `ANTHROPIC_DEFAULT_HAIKU_MODEL` (docs: "also used for background
  functionality"). Make sure the haiku alias points to a cheap model, or
  background calls (title, summaries) run on something dear.
- Do not move all agents to Haiku. The tester writes the specs everything else
  follows; a weak spec means rework, which costs more than it saves.

---

## Part C. Log analysis

Done above. Script: `tools/analyze-openrouter-log.py` (requires pandas; pass
the CSV export path). Re-run it on a new export to check savings.

## Order I would do it
1. Read the log (Part C). One hour.
2. Item 5 (cache check) and item 4 (runner logging).
3. Item 1 (architect reads `deferred.md` by search). Five-minute edit.
4. Items 3 and 10 (model routing), after the log says Opus is costly.
5. Items 2, 7, 8 (file splits), then 9, 11.

## Sources used
- OpenRouter prompt caching: https://openrouter.ai/docs/guides/best-practices/prompt-caching
- OpenRouter with Claude Code: https://openrouter.ai/docs/guides/guides/coding-agents/claude-code-integration
- Claude Code env vars: https://code.claude.com/docs/en/env-vars
- Claude Code subagents: https://code.claude.com/docs/en/sub-agents
- Repo files named in each item.
