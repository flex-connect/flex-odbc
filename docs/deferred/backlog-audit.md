# Backlog audit

Cumulative verdicts for the deferred log and backlog grooming. Run with
`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button); the
format and rules are in `.claude/skills/backlog-audit/SKILL.md`.

- Date: 2026-12-27
- Base: `origin/main` at `2120401d` (worktree `audit-2026-12-26` at `529d491b`, merge-base `7753b981`)
- Inputs: `.local/queue/backlog-scan.json` (scan of `2120401d`), `docs/deferred/open.md`, `docs/deferred/archive/2026-12.md`, `docs/roadmap.md`, `.local/queue/tasks.json`
- Counts: 1 open, 17 closed, 2 actionable, 5 conditional, 5 accepted, 0 blocked, 0 needs-human, 0 disputed, 10 G (30 rows: 7 open DEFs, 13 closed DEFs, 10 G)

## Current verdicts

| ID | Kind | Status | Priority | Effort | Rationale | Evidence | Action / Trigger | Task |
|---|---|---|---|---|---|---|---|---|
| DEF-2026-12-26-token-opt-compaction-window | DEF | conditional | low | S | 256000 is cheapest at today's uncached rate; 192000 is ~+4.7% cost for ~32% less prompt volume, so the decision waits for a week of per-model usage data | `docs/deferred/open.md:6-9`, `docs/deferred/archive/2026-12.md:5-10`, `.claude/settings.local.json:6`, `docs/agent-changes/token-opt-followup.md:75-77,98-101`, `scripts/queue-usage.ps1` | after a week of `usage-model` data (PR #993 logging), run `.\scripts\queue-usage.ps1 -Days 7` and decide 256000 vs 192000 (160000 only if ~94.3% hit is acceptable) | — |
| DEF-2026-12-26-token-opt-per-invocation-reasoning | DEF | conditional | low | S | reasoning is 57% of completion; the `triage` label runs `task-architect` on sonnet, and `CLAUDE_CODE_DISABLE_THINKING=1` is unverified on the DeepSeek presets | `docs/deferred/open.md:11-14`, `docs/deferred/archive/2026-12.md:12-17`, `scripts/queue-runner/triage.ps1:1099`, `scripts/queue-runner/delivery.ps1:1682`, `.claude/agents/task-triage.md:5`, `docs/agent-changes/token-opt-followup.md:65-71` | after a week of `usage-model` data, verify the preset effect and trial on one label with a rework/turns/blocked quality gate | — |
| DEF-2026-12-26-token-opt-soft-maxturns | DEF | conditional | low | S | optional soft `maxTurns` cap on `task-coder`/`task-tester`; CLI frontmatter support unverified | `docs/deferred/open.md:16-19`, `docs/deferred/archive/2026-12.md:19-24`, `.claude/agents/task-coder.md:1-6`, `.claude/agents/task-tester.md:1-6`, `docs/agent-changes/token-opt-followup.md:102-104` | verify the installed CLI supports `maxTurns` in agent frontmatter; trial or drop | — |
| DEF-2026-12-26-token-opt-usage-open-questions | DEF | conditional | low | S | open questions 1-3, 9, and 10 need a week of per-model usage data from the PR #993 logging | `docs/deferred/open.md:21-24`, `docs/deferred/archive/2026-12.md:26-31`, `docs/agent-changes/token-opt-followup.md:53-89`, `scripts/queue-usage.ps1` | after a week, run `.\scripts\queue-usage.ps1 -Days 7` (and `-Json`) and record the answers in `docs/agent-changes/token-opt-followup.md` | — |
| DEF-2026-12-24-tonic-bearer-metadata-zeroize | DEF | closed | — | — | resolved by the 2026-12-24 OOB fix: the bearer metadata is backed by a `Zeroizing<Vec<u8>>` owner via `Bytes::from_owner`, so the header bytes are wiped when the last clone drops | `docs/deferred/archive/2026-12.md:33-39`, `sdk/src/ipc/grpc.rs:384-401` | — | — |
| DEF-2026-12-24-perf-ci-stage2-compare-enforce | DEF | open | medium | M | Stage 2 landed in `perf-ci-stage2` (#980/#984/#992): runner-captured release baselines, merge-base `-Compare ... -Enforce -RequireMatch`, and all four provenance keys (`commit`, `cpu`, `dll_sha256`, `jar_sha256`) ignored in every comparison (value, presence, and absence; owner decision 2026-12-24); the job stays non-required until the Stage 3 evidence rule is met | `.github/workflows/ci.yml:968-1072` (worktree; origin/main `2120401d` adds `needs: build` at `:978` and `flex-odbc-binaries` at `:1009` via #998), `.github/workflows/perf-benchmark.yml:153`, `tools/perf/src/report.rs:271`, `docs/performance/agreed-findings.md:450-492`, `docs/adr/0016-performance-benchmarking.md` §4 amendment and §8 Stage 2, `docs/adr/0016-performance-benchmarking-grill-notes.md`, `docs/test-specs/phase-0/perf-ci-per-push.md:515-528`, `docs/deferred/archive/2026-12.md:41-47` | collect 20 green enforced runs across ≥2 runner images; owner decision for the required-check promotion (Stage 3), including the grill open questions on recording the runner image and requiring a demonstrated regression catch | — |
| DEF-2026-12-24-browse-connect-pwd-residual | DEF | accepted | low | S | accepted residual: `BrowseConnectRequest` has no auth material field, so `browse_wire_connection_string` keeps `PWD`, `ApiKey`, and `AccessToken` in `in_connection_string`; the `auth_config`/`connect` path drops all seven keys | `docs/deferred/archive/2026-12.md:148-153`, `docs/deferred/open.md:31-34`, `sdk/src/odbc/auth/echo.rs:39-63`, `proto/connection.proto:75-78`, ADR 0009 decision 9 | a wire change adding structured auth to browse; drop the three keys and close the DEF | — |
| DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type | DEF | conditional | low | S | fixture-table portability landed (#972); only the Trino sidecar's missing LONGVARCHAR metadata and fixture seed remain | `docs/deferred/archive/2026-12.md:576-609`, `docs/deferred/open.md:36-39`, #972 (`8964e0f3`), `docs/test-specs/phase-10/longvarchar-20kb.md`, `tools/sqlserver-baseline/QueryBaselines.cs:187-189`, `test-data/expected/longvarchar_20kb.csv`, `docs/compliance/compliance-map.md:121-122` | Trino sidecar baseline or documented skip; seed `dbo.longvarchar_fixture` | — |
| DEF-2026-12-17-secrets-auth-hardening-accepted-limitati | DEF | closed | — | — | resolved by `structured-auth-mandatory` (owner decision 2026-12-24): `wire_connection_string` drops all seven secret keys unconditionally and Basic requires `supports_auth_material`; the tonic bearer metadata is wiped via a zeroizing `Bytes` owner | `docs/deferred/archive/2026-12.md:1388-1415`, ADR 0009 decision 9 | — | — |
| DEF-2026-12-17-end-to-end-30x-no-resend-over-a-real-htt | DEF | closed | — | — | resolved by task real-tls-307-no-resend-tier: `winhttp_does_not_follow_a_307` drives the production `https_request` against a real loopback HTTPS listener answering 307 and asserts one request and one body; it stays GH-runner-only and ignored in the default hermetic gate | `docs/deferred/archive/2026-12.md:1435-1457`, `sdk/src/platform/winhttp.rs:765`, `.github/workflows/ci.yml:594-598` | — | — |
| DEF-2026-12-15-sqlgetdescrec-rejects-populated-implicit | DEF | closed | — | — | resolved by task sql-documented-deviation-closeout; reference-first bookmark record 0 on the implicit and explicit ARD, APD/IPD/IRD 07009; tested by get_desc_rec_bookmark_record_through_the_dll (ANSI and wide) | `docs/deferred/archive/2026-12.md:2203-2232`, `sdk/abi-tests/tests/statement_descriptor.rs:6214` | — | — |
| DEF-2026-12-12-sqlparamdata-with-a-null-valueptrptr-pag | DEF | closed | — | — | resolved by task sql-documented-deviation-closeout; reference gap, the general output-pointer rule makes a null ValuePtrPtr HY009 during data at execution with no request and phase recovery; tested by param_data_null_value_ptr_is_hy009_during_data_at_execution | `docs/deferred/archive/2026-12.md:2841-2868`, `test-harness/tests/statement_parameter_execution.rs:435` | — | — |
| DEF-2026-12-11-csv-samples-route-integratedauth-but-do | DEF | closed | — | — | owner decision 2026-12-24: the CSV/H2 samples stay accept-and-route only and will not run SSPI; the host contract is verified against the mock sidecar | `docs/deferred/archive/2026-12.md:3082-3100`, ADR 0011 decision 2 | — | — |
| DEF-2026-12-08-sql-driver-odbc-ver-capture-is-03-52-the | DEF | closed | — | — | resolved by task sql-documented-deviation-closeout; reference-first ODBC 3.5 host answers 03.50 (length 5) while the 03.52 capture stays a documented deviation matched by return only | `docs/deferred/archive/2026-12.md:4846-4873`, `test-harness/tests/connection_get_info.rs:90`, `sdk/abi-tests/tests/connect.rs:3521` | — | — |
| DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq | DEF | closed | — | — | owner decision 2026-12-24: the recordless DM path is a Driver Manager behavior, not a host defect; won't-do | `docs/deferred/archive/2026-12.md:4932-4956` | — | — |
| DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr | DEF | closed | — | — | owner decision 2026-12-24: JWT bearer, token exchange, DPoP, and OAuth2 over mTLS are explicitly not supported and won't be done | `docs/deferred/archive/2026-12.md:5516-5538`, ADR 0009 decision 10 | — | — |
| DEF-2026-12-05-multibyte-ansi-cursor-name-truncation-is | DEF | closed | — | — | resolved by task sql-get-cursor-name-multibyte-ansi-capture; UTF-8 manifest capture and CP_ACP replay landed | `docs/deferred/archive/2026-12.md:7238-7280`, queue task `sql-get-cursor-name-multibyte-ansi-capture` (done, PR #979) | — | — |
| DEF-2026-12-05-the-wide-dm-path-access-violates-on-a-no | DEF | closed | — | — | resolved by task sql-native-sql-w-invalid-handle-direct-ffi; the direct-FFI host-local test pins `SQL_INVALID_HANDLE` for a freed and never-issued DBC and the wide DM crash is DM-owned | `docs/deferred/archive/2026-12.md:7350-7371`, `test-harness/tests/sql_normalization_passthrough.rs:721` | — | — |
| DEF-2026-12-24-perf-mock-dm-baseline-stale | DEF | closed | — | — | resolved by #970; `mock-dm.json` refreshed to 28 phases and the legacy-prefix allowance removed | `docs/deferred/archive/2026-12.md:49-76`, #970 (`d3eca0f6`) | — | — |
| DEF-2026-12-18-sql-normalization-seam-adr | DEF | closed | — | — | ADR 0022 accepted and implemented; seam, capability bit, and tsql/ansi profiles landed | `docs/deferred/archive/2026-12.md:1109-1132`, #876 (`5b56eda9`), #879 (`8e8d13ab`), #969 (`8f4e6b81`) | — | — |
| G1 | G | closed | — | — | stale-DEF warning for `perf-mock-dm-baseline-stale` is gone after #970 closed the DEF | `backlog-scan.json` reports no stale-def warning for `perf-mock-dm-baseline-stale`; `docs/deferred/archive/2026-12.md:49-76` | — | — |
| G2 | G | accepted | low | S | false positive: done task `longvarchar-200kb-fixture` mentions the DEF, which stays conditional on the Trino sidecar; no open task link | `scripts/check-backlog.ps1` warning on `8964e0f3`; `docs/deferred/archive/2026-12.md:576-609,1637-1653` | accept the warning as a false positive; revisit if a Trino baseline task is queued | — |
| G3 | G | accepted | low | S | false positive: done task `perf-ci-stage2-enforce` explicitly leaves Stage 3 open; no open `- Task:` link | `backlog-scan.json:26-34`, `docs/deferred/archive/2026-12.md:41-47`, `tasks.json:61867` | accept the warning as a false positive; revisit if a Stage 3 task is queued | — |
| G4 | G | accepted | low | S | false positive: done task `structured-auth-mandatory` explicitly records the residual; the DEF stays accepted | `backlog-scan.json:36-44`, `docs/deferred/archive/2026-12.md:148-153`, `tasks.json:61717` | accept the warning as a false positive; revisit if a browse wire-change task is queued | — |
| G5 | G | closed | — | — | fixed this run: `docs/roadmap.md:985` now names `main` and records the remaining ADR 0025 owner sign-off; all phase-12 tasks are done/merged and `e265c5be` is in `origin/main` and `v0.1.1` | `docs/roadmap.md:985`, `e265c5be` (#820), `docs/architecture/doc-code-audit.md:983` D94 | — | — |
| G6 | G | closed | — | — | fixed this run: the stale line-range citations in this deliverable were refreshed to the current archive ranges after #996 inserted 28 lines | `docs/deferred/archive/2026-12.md` headings at `:5,12,19,26,33,41,49,148,576,1109,1388,1435,1637,2203,2841,3082,4846,4932,5516,7238,7350` | — | — |
| G7 | G | closed | — | — | fixed this run: the three non-standard archive headings (`implemented`, `superseded`, `retired`) were normalized to `resolved (...)` with the reason | `docs/deferred/archive/2026-12.md:1204,3380,5646`, `docs/deferred.md:27-29`, `tools/backlog-dashboard/backlog_scan.py:550,601-612,622` | — | — |
| G8 | G | actionable | low | S | `open.md` and `backlog-audit.md` use `#def-...` id-only anchors that do not match GitHub heading slugs; the scan rewrites in memory and never validates the written anchor | `docs/deferred/open.md:9,14,19,24,29,34,39`, `docs/deferred/backlog-audit.md:16-45`, `tools/backlog-dashboard/backlog_scan.py:80-112,566-584`, `docs/test-specs/phase-11/rulebook-consolidation.md:833` | align the rulebook and anchors with GitHub slugs, or document the id-only convention as dashboard-only and make the scan validate the written anchor | audit-g8-detail-anchor-convention |
| G9 | G | actionable | low | S | `.claude/rules/wire-capabilities.md:74-76` says `PWD`/`ApiKey`/`AccessToken` drop "when `ConnectRequest.auth` is present"; `echo.rs:39-50` drops all seven unconditionally after #991 | `.claude/rules/wire-capabilities.md:74-76`, `sdk/src/odbc/auth/echo.rs:30-50`, #991 (`98972442`) | update the rule text to say all seven keys are dropped unconditionally (operator-applied; the lane cannot write `.claude/`) | audit-g9-wire-capabilities-rule |
| G10 | G | accepted | low | S | rulebook §7.5 prescribes four lines (heading, Function, Needed, Detail), so `scripts/check-backlog.ps1` field checks are vacuous for all 7 open items; the 3 stale warnings come from done-task text matching | `docs/deferred/open.md:6-39`, `docs/test-specs/phase-11/rulebook-consolidation.md:827-846`, `scripts/check-backlog.ps1:8-24` | accept as by-design per rulebook §7.5; revisit if the rulebook restores `- Task:`/`- PR:` fields | — |

## Grooming findings

### G1 — stale-DEF warning for `DEF-2026-12-24-perf-mock-dm-baseline-stale` (closed)

- Evidence: the scan at `d3eca0f6` reported the stale-def warning; #970
  (`d3eca0f6`) refreshed `tools/perf/baselines/mock-dm.json` to the 28
  `mock::PHASES` names and removed the legacy-prefix allowance, and the DEF is
  resolved in `docs/deferred/archive/2026-12.md:49-76`. The scan at `2120401d`
  reports no warning for it.
- Smallest action: none; closed.

### G2 — stale-DEF warning for `DEF-2026-12-21-longvarchar-200kb-capture-uses-text-type` (accepted)

- Evidence: `scripts/check-backlog.ps1` warns that done task
  `longvarchar-200kb-fixture` mentions the open DEF. The task's archive entry
  (`docs/deferred/archive/2026-12.md:1637-1653`) records the fixture-table
  resolution and names the remaining conditional; the DEF
  (`docs/deferred/archive/2026-12.md:576-609`) stays open as conditional on the
  Trino sidecar's missing `LONGVARCHAR` type and fixture seed. The scan reads
  open.md `- Task:` fields and task text, not archive `- Task:` fields, so
  annotating the archive would not silence it.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a Trino baseline task is queued.

### G3 — stale-DEF warning for `DEF-2026-12-24-perf-ci-stage2-compare-enforce` (accepted)

- Evidence: `backlog-scan.json:26-34` warns that done task
  `perf-ci-stage2-enforce` mentions the open DEF. The task goal
  (`tasks.json:61867`) explicitly leaves Stage 3 open; the archive
  (`docs/deferred/archive/2026-12.md:41-47`) records Stage 2 only;
  `docs/test-specs/phase-0/perf-ci-per-push.md:515-528` keeps the DEF open for
  Stage 3.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a Stage 3 task is queued.

### G4 — stale-DEF warning for `DEF-2026-12-24-browse-connect-pwd-residual` (accepted)

- Evidence: `backlog-scan.json:36-44` warns that done task
  `structured-auth-mandatory` mentions the accepted DEF. The task goal
  (`tasks.json:61717`) says keep `browse_connect` as-is and record the residual;
  `sdk/src/odbc/auth/echo.rs:55-63` still drops only four keys;
  `proto/connection.proto:75-78` has no auth field.
- Smallest action: accept the warning as a false positive; no `- Task:` link
  and no new queue task. Revisit if a browse wire-change task is queued.

### G5 — roadmap Phase 12 drift (closed)

- Evidence: `docs/roadmap.md:985` said `in progress` on branch
  `feat/windows-installer`; `git branch -a --list "*windows-installer*"`
  returns no refs; `e265c5be` (#820) is an ancestor of `origin/main` and is
  contained by tag `v0.1.1`; all nine phase-12 tasks in `tasks.json` are
  `done`/`merged` (PRs #820, #828, #829, #839, #856, #882, #925, #926, #933).
  Already recorded as architecture audit D94
  (`docs/architecture/doc-code-audit.md:983`).
- Fix applied: `docs/roadmap.md:985` now names `main` and records the remaining
  ADR 0025 owner sign-off.

### G6 — stale line-range citations in `docs/deferred/backlog-audit.md` (closed)

- Evidence: #996 (`76fb8e69`) inserted 28 lines into
  `docs/deferred/archive/2026-12.md`, shifting every later entry; 13 prior
  line-range citations were stale.
- Fix applied: this deliverable's citations were refreshed to the current
  archive ranges (verified against the archive headings).

### G7 — archive terminal-state vocabulary (closed)

- Evidence: `docs/deferred/archive/2026-12.md:1204` used `implemented`,
  `:3380` used `superseded`, `:5646` used `retired`; `docs/deferred.md:27-29`
  says `resolved (...)`; `tools/backlog-dashboard/backlog_scan.py:550,601-612,622`
  tests `startswith("resolved")` and `^open`, so these three states fell outside
  both drift predicates.
- Fix applied: the three headings were normalized to `resolved (...)` with the
  reason (`resolved (2026-12-17, implemented in 3fdd0ef6)`,
  `resolved (2026-12-15, superseded: HYC00 policy)`,
  `resolved (2026-12-10, retired: obsolete, task 8-auth-docs-reconcile)`).

### G8 — id-only Detail anchors (actionable)

- Evidence: `docs/deferred/open.md:9,14,19,24,29,34,39` and
  `docs/deferred/backlog-audit.md:16-45` use
  `docs/deferred/archive/2026-12.md#def-<id>`; GitHub's heading slug includes
  the full heading text (`tools/backlog-dashboard/backlog_scan.py:80-84`), so
  the written anchors do not match. `backlog_scan.py:87-112` resolves each
  Detail by DEF id and rewrites it in memory before the stale-anchor check
  (`:566-584`), so the written anchor is never validated. The id-only
  convention is prescribed by
  `docs/test-specs/phase-11/rulebook-consolidation.md:833`.
- Smallest action: update the rulebook and the 7 open.md anchors (and the audit
  rows) to GitHub heading slugs, or document that id-only anchors are
  dashboard-only and make the scan validate the written anchor. Queued as
  `audit-g8-detail-anchor-convention`.

### G9 — wire-capabilities rule drift (actionable)

- Evidence: `.claude/rules/wire-capabilities.md:74-76` says
  `wire_connection_string` drops `PWD`, `ApiKey`, and `AccessToken` "when
  `ConnectRequest.auth` is present"; `sdk/src/odbc/auth/echo.rs:30-50` drops
  all seven unconditionally after #991 (`98972442`). The rule text predates the
  structured-auth-mandatory change.
- Smallest action: update the rule text to say all seven keys are dropped
  unconditionally (operator-applied; the lane cannot write `.claude/`). Queued
  as `audit-g9-wire-capabilities-rule` with `-AllowSensitiveDeliverable`.

### G10 — open.md condensed format omits `- Task:`/`- PR:` (accepted)

- Evidence: `docs/deferred/open.md:6-39` has only `Function`/`Needed`/`Detail`;
  `docs/test-specs/phase-11/rulebook-consolidation.md:827-846` prescribes
  exactly four lines; `scripts/check-backlog.ps1:8-24` field checks are
  therefore vacuous for all 7 open items, and the 3 stale warnings come from
  done-task text matching instead.
- Smallest action: accept as by-design per rulebook §7.5; revisit if the
  rulebook restores `- Task:`/`- PR:` fields.

## Disputed — human decision required

None.

## Closed this run

None. No DEF was closed in this run; the 13 closed DEF rows above were closed
in prior runs and remain closed (archive entries `resolved` with `- Resolved (`
bullets; absent from `docs/deferred/open.md`).

## Closed in prior runs (2026-12-24)

- `DEF-2026-12-24-perf-mock-dm-baseline-stale` — resolved by #970
  (`d3eca0f6`); archive entry `docs/deferred/archive/2026-12.md:49-76` is
  `resolved (2026-12-24, perf-dm-baseline-refresh)` with a
  `- Resolved (2026-12-24, perf-dm-baseline-refresh):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-18-sql-normalization-seam-adr` — resolved by ADR 0022
  implementation #876 (`5b56eda9`) and #879 (`8e8d13ab`), accepted in #969
  (`8f4e6b81`); archive entry `docs/deferred/archive/2026-12.md:1109-1132` is
  `resolved (2026-12-24, ADR 0022 implementation #876/#879)`; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-07-oauth2-grants-beyond-code-pkce-client-cr` — owner decision
  2026-12-24: the JWT bearer grant (RFC 7523), token exchange (RFC 8693),
  DPoP/token binding (RFC 9449), and OAuth2 over mutual TLS (RFC 8705) are
  explicitly not supported and won't be done; archive entry
  `docs/deferred/archive/2026-12.md:5516-5538` is
  `resolved (2026-12-24, won't-do)` with a
  `- Resolved (2026-12-24, won't-do):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-11-csv-samples-route-integratedauth-but-do` — owner decision
  2026-12-24: the CSV/H2 samples stay accept-and-route only and will not run
  SSPI (won't-do / by design); the host contract is verified against the mock
  sidecar and the samples' own tests cover accepting and recording the marker;
  archive entry `docs/deferred/archive/2026-12.md:3082-3100` is
  `resolved (2026-12-24, won't-do / by design)` with a
  `- Resolved (2026-12-24, won't-do / by design):` bullet; absent from
  `docs/deferred/open.md`.
- `DEF-2026-12-08-the-dm-posts-no-01004-for-a-truncated-sq` — owner decision
  2026-12-24: the recordless DM path is a Driver Manager behavior, not a host
  defect (won't-do); the driver's own `01004` stays pinned by the ABI tier and
  the DM tier keeps accepting `01004` or no record with a `NOTE`; archive entry
  `docs/deferred/archive/2026-12.md:4932-4956` is
  `resolved (2026-12-24, won't-do)` with a
  `- Resolved (2026-12-24, won't-do):` bullet; absent from
  `docs/deferred/open.md`.
