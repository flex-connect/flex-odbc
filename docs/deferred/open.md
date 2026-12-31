# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-30-nuget-maven-dependency-scan-gap — NuGet and Maven sample dependencies have no CI vulnerability or license scan — open
- Function: security
- Needed: NuGet and Maven sample dependencies have no CI vulnerability or license scan; Dependabot version updates cover them, and the GitHub security-updates setting needs operator confirmation.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-30-nuget-maven-dependency-scan-gap`

### DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation — SQLNumParams replay scenario prepare_marker_in_quoted_identifiers is a SQLSRV32 bracketed-identifier capture deviation — open
- Function: SQLNumParams
- Needed: Documented limitation: the host parser uses the SQLGetInfo default `"` identifier quote char, so `[name?column]` counts 1 marker; the frozen SQLSRV32 capture counts 0. The scenario source now uses `"name?column"`; re-capture is pending and the scenario stays in PENDING_REPLAY.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation`

### DEF-2026-12-29-q3-queued-cancel-observable-race — Q3 queued-cancel tests poll state set before the queued marker is registered — open
- Function: test-harness
- Needed: The Q3 queued-cancel tests poll the executing flag or a cleared diagnostic, both set before `session.enqueue`; a preempted worker lets `SQLCancel` return `NoOperation` and the queued call proceeds. Closing the window needs a host-side post-enqueue observable or setting the state after enqueue.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-29-q3-queued-cancel-observable-race`

### DEF-2026-12-26-token-opt-compaction-window — compaction window 256000 -> 192000/160000 decision waits for a week of per-model usage data — open
- Function: tooling
- Needed: the token-optimization analysis says 256000 is cheapest at today's uncached rate and 192000 is ~+4.7% cost for ~32% less prompt volume (160000 only holds ~94.3% cache hit); keep 256000 until a week of normal lane traffic with the per-model `usage-model` logging from PR #993, then run `.\scripts\queue-usage.ps1 -Days 7` and decide against the gate (cache hit >= 95%, cost <= baseline, rework not rising). Operator-applied setting in `.claude/settings.local.json`; not a repo change.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-26-token-opt-compaction-window`

### DEF-2026-12-26-token-opt-per-invocation-reasoning — `CLAUDE_CODE_DISABLE_THINKING=1` trial on the `triage`/`pr-followup` labels waits for per-model usage data and preset verification — open
- Function: tooling
- Needed: reasoning is 57% of completion tokens (the `triage` label 86.8% thinking, `architect` 63.8%); the `triage` label runs `--agent task-architect` on sonnet, so disabling thinking there hits the architect's recovery reasoning, and it is unverified whether `CLAUDE_CODE_DISABLE_THINKING=1` affects the configured DeepSeek presets. After a week of `usage-model` data, confirm which models the labels run and whether the variable stops thinking on the preset, then trial on one label with a quality gate (rework rate, turns/task, blocked rate) and revert if quality drops.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-26-token-opt-per-invocation-reasoning`

### DEF-2026-12-26-token-opt-usage-open-questions — token-optimization open questions 1-3, 9, and 10 wait for a week of per-model usage data — open
- Function: tooling
- Needed: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data. After a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer the questions, and record the answers in `docs/agent-changes/token-opt-followup.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-26-token-opt-usage-open-questions`

### DEF-2026-12-24-perf-ci-stage2-compare-enforce — CI perf job Stage 2 compare/enforce landed; Stage 3 required-check promotion remains — open
- Function: ci
- Needed: Stage 2 landed in `perf-ci-stage2` (#980/#984): runner-captured release baselines (`mock-release.json` is the DLL transport), merge-base `-Compare ... -Enforce -RequireMatch` in the non-required CI `perf` job, and all four provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) ignored in every comparison (value, presence, and absence; owner decision 2026-12-24); remaining: collect 20 green enforced runs across ≥2 runner images, then the owner decision for the required-check promotion (including the grill notes' open questions on recording the runner image and requiring a demonstrated regression catch).
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-ci-stage2-compare-enforce`
