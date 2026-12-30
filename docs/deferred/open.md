# Deferred work — open items

Open items only. Full history and detail: `docs/deferred/archive/YYYY-MM.md`.
Record new items in this file using the format in `docs/deferred.md`.

### DEF-2026-12-29-sqlnumparams-bracketed-identifier-capture-deviation — SQLNumParams replay scenario prepare_marker_in_quoted_identifiers is a SQLSRV32 bracketed-identifier capture deviation — open
- Function: SQLNumParams
- Needed: SQLSRV32 treats the `?` inside `[name?column]` as identifier text and reports 0 markers; ADR 0043 decision 3 makes `[` ordinary text for every profile, so the host reports 1. The frozen baseline is unchanged; the scenario is in PENDING_REPLAY.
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

### DEF-2026-12-26-token-opt-soft-maxturns — soft `maxTurns` cap on `task-coder`/`task-tester` waits for CLI frontmatter support verification — open
- Function: tooling
- Needed: the token-optimization drafts propose an optional soft `maxTurns` cap on `task-coder` and `task-tester` only; verify the installed CLI supports a `maxTurns` frontmatter key first, then trial and measure turns/task and rework, or drop the item.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-26-token-opt-soft-maxturns`

### DEF-2026-12-26-token-opt-usage-open-questions — token-optimization open questions 1-3, 9, and 10 wait for a week of per-model usage data — open
- Function: tooling
- Needed: `docs/agent-changes/token-opt-followup.md` open questions 1-3 (cost model, large-prompt misses, provider burst), 9 (per-subagent usage), and 10 (priorities) need per-model usage data; PR #993 added `usage-model`/`usage-meta` logging and `scripts/queue-usage.ps1` reads it, but there is less than a week of post-change data. After a week of normal lane traffic, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`), answer the questions, and record the answers in `docs/agent-changes/token-opt-followup.md`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-26-token-opt-usage-open-questions`

### DEF-2026-12-24-perf-ci-stage2-compare-enforce — CI perf job Stage 2 compare/enforce landed; Stage 3 required-check promotion remains — open
- Function: ci
- Needed: Stage 2 landed in `perf-ci-stage2` (#980/#984): runner-captured release baselines (`mock-release.json` is the DLL transport), merge-base `-Compare ... -Enforce -RequireMatch` in the non-required CI `perf` job, and all four provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) ignored in every comparison (value, presence, and absence; owner decision 2026-12-24); remaining: collect 20 green enforced runs across ≥2 runner images, then the owner decision for the required-check promotion (including the grill notes' open questions on recording the runner image and requiring a demonstrated regression catch).
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-perf-ci-stage2-compare-enforce`

### DEF-2026-12-24-browse-connect-pwd-residual — `browse_connect` still sends `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` — accepted
- Function: SQLBrowseConnect, SQLBrowseConnectW
- Needed: `BrowseConnectRequest` has no auth material field, so `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string` (ADR 0009 decision 9); a wire change adding structured auth to browse is required to drop them.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-24-browse-connect-pwd-residual`

### DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type — 200 KB LONGVARCHAR query case captures SQL Server `text`/`varchar(max)` spellings — open
- Function: cross-cutting
- Needed: the Trino sidecar trigger fired (its ANSI profile passes `varchar(max)`/`text` through and Trino rejects them); the fixture-table resolution landed in `fix/longvarchar-fixture-table`: the case is now `longvarchar_20kb` with pure ANSI query text `select long_text from longvarchar_fixture`, and the capture tool creates/drops `dbo.longvarchar_fixture (long_text text)` with one 20,000-byte `a` cell. The old SQL Server-spelled SQL stays as an ANSI pass-through fixture (`ansi_pass_longvarchar_tsql_spelling`). Remaining conditional: the Trino sidecar has no `LONGVARCHAR` type, so its metadata (`SQL_VARCHAR` 12) still differs from the captured `-1`/`2147483647`; that needs a Trino baseline or documented skip, and its fixture seed needs `dbo.longvarchar_fixture`.
- Detail: `docs/deferred/archive/2026-12.md#def-2026-12-21-longvarchar-200kb-capture-uses-text-type`
