# Environment handoff

**How to use this file:** start a new session and say
“Read `docs/handoff.md` and follow it.” This file is not auto-loaded like
`CLAUDE.md`; name it explicitly in the first message.

**Repo:** `C:\Users\xsgao\repos\flex-connect\flex-odbc`
**Branch:** `main` (start from the current tip; the environment review is complete)

The environment review and completion pass are done. Driver work follows
`docs/roadmap.md` and D19: keep the narrow end-to-end query slice green
(connect → `SQLExecDirect` → `SQLFetch` → `SQLGetData` → `SQLFreeHandle(STMT)`),
then widen support one function at a time.

## Read first

- `CLAUDE.md` — roles, spec precedence, ODBC 3.5 target, invariants, guardrails
- `docs/roadmap.md` — D1–D19, phases, orchestration protocol, ledger
- `docs/adr/0001-sidecar-per-environment.md`
- `docs/adr/0002-ipc-concurrency-cancellation.md`
- `docs/deferred.md`
- `.claude/skills/odbc-test-author/SKILL.md`
- `.claude/agents/odbc-tester.md`, `odbc-coder.md`, `odbc-reviewer.md`
- `tools/sqlserver-baseline/README.md`
- `test-harness/README.md`
- `DEVELOPMENT.md` — test tiers, counts, test-first rules

## Current state to verify (do not assume it is correct)

- `main` is at or after the environment-completion commit; the working tree is
  clean; the recent PRs are merged.
- Proto is a flat domain set under `proto/` (`driver.proto` envelope plus
  `env`, `connection`, `statement`, `result`, `page`, `row`); pinned-bytes wire
  tests exist. The envelope carries the lifecycle entries and the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`; only `exec_direct`, `fetch`, and `free_stmt` are sent today.
  `OperationResponse.result` carries `Result`/`Column` metadata and
  `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell` batch with
  `has_more`; the host asks for `PAGE_SIZE` (100) rows per page.
- Conformance tests are `process_lifecycle`, `query_baseline_replay`,
  `statement_free`, `statement_exec_direct`, `statement_fetch`,
  `statement_get_data`, `transport_failures`, and `function_baseline_replay`
  (baseline replay against the mock). Parent teardown relies on the Driver Manager; the
  assumption and the future close marker are in `docs/deferred.md`.
- Test-first workflow, spec precedence, and the ODBC 3.5 target are in
  `CLAUDE.md`; roadmap D16 and the tester → coder → reviewer orchestration are
  in `docs/roadmap.md`.
- The `odbc-test-author` skill and the `odbc-tester`, `odbc-coder`, and
  `odbc-reviewer` agents are committed under `.claude/`.
- `.claude/settings.json` exists: it allows read-only git, cargo, dotnet, and
  mvn commands through PowerShell. The PowerShell deny entries for `git push`
  and `gh pr` were removed; PowerShell `gh issue create` remains denied, as do
  the Bash deny rules and the git merge/rebase/reset/clean denies.
- SQL Server baselines: 64 function scenarios in
  `test-data/expected/function-baselines.json` and three query
  fixtures; `tools/sqlserver-baseline` owns capture. Connect steps record
  input kind and output length (never the connection string).
- Replay exists (`test-harness/src/function_baseline_replay.rs`): flex/portable scenarios
  replay through `DriverApi` and the baseline matcher; scenarios that cannot
  replay yet are in `PENDING_REPLAY` with reasons, and every explicit entry
  is re-validated (a green entry is stale and must be removed). The
  environment review that led to this state is in the completion pass's
  commit history (the environment-completion commits just after the handoff
  commit); the operative decisions live in `docs/roadmap.md`.
- The query tier exists (`test-harness/src/query_baseline_replay.rs`, CLI `--queries`):
  it drives execute → fetch → `SQLGetData` for the three `query_cases()` and
  compares the rows with the captured `query-baselines.json`; the expected CSVs
  are generated human-readable views. The Rust, C#, and Java samples are
  CSV-backed and load `customers.csv`/`orders.csv` from
  `FLEX_ODBC_SAMPLE_DATA`, which `SidecarConfig` sets for every spawned
  sidecar.
- CI does not run SQL Server; the checked-in baselines are the CI oracle.
- Issues #1 (timeouts/cancel) and #22 (idle sidecar) track deferred work.

## What to verify

The environment review and completion pass are done. Verify rather than redo:

1. `git status -sb` and `git log --oneline -8`.
2. `.\scripts\test.ps1` is green end to end.
3. `cargo run -p flex-odbc-test-harness -- --library --replay --sidecar
   "<mock sidecar>"` reports 48 passed, 25 pending, 0 failed.
4. `cargo run -p flex-odbc-test-harness -- --library --queries --sidecar
   "<sample command>"` reports 3 passed, 0 failed for the Rust, C#, and Java
   samples.
5. The skill and the three agents load and match
   `docs/roadmap.md#orchestration-protocol`.

## Output

- A short verification report (what passed, what drifted).
- Read-only until the user approves the next step.

## First actions

1. `git status -sb` and `git log --oneline -8`.
2. Run the gate and the replay CLI.
3. Report drift, if any.

The `SQLAllocHandle(STMT)` connected-connection gate,
`SQLFreeHandle(SQL_HANDLE_STMT)` (a best-effort `free_stmt` before the local
free), `SQLExecDirect` (including `SQLDisconnect` statement invalidation),
`SQLFreeStmt` (all four options, `SQL_DROP` sending the same `free_stmt`
notification), `SQLFetch`, `SQLGetData` (ANSI, `SQL_C_CHAR`), and
`SQLCloseCursor` (host-local, `24000` when no cursor is open) have landed, per
`docs/test-specs/phase-0/sql-alloc-handle-stmt-gate.md`,
`docs/test-specs/phase-0/sql-free-handle-stmt.md`,
`docs/test-specs/phase-0/sql-exec-direct.md`,
`docs/test-specs/phase-0/sql-free-stmt.md`,
`docs/test-specs/phase-2/sql-fetch.md`,
`docs/test-specs/phase-2/sql-get-data.md`, and
`docs/test-specs/phase-2/sql-close-cursor.md`. `SQLFetch` landed early in Phase 2
per roadmap D19: it advances the cursor over the `Page` buffered by
`SQLExecDirect` and sends `FetchRequest` only when that page reports
`has_more`. `SQLGetData` reads unbound character columns from the buffered page
with reference indicator semantics. The CSV backend and the query tier
(`--queries`) landed: the samples read the fixture CSVs from
`FLEX_ODBC_SAMPLE_DATA`, and the tier compares their execute/fetch/get-data
rows with `query-baselines.json`. Work proceeds vertically along the query
path, not horizontally across execution entrypoints: per ADR 0003, the
foundation PR (extract `ResultSet`/`Cursor` and add the implicit descriptor
objects) comes first, then the metadata functions
(`SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, then `SQLRowCount`
returning `-1`), one function per PR, then `SQLBindCol`. `SQLPrepare` and
`SQLExecute` are the horizontal counterpart to `SQLExecDirect` and come after
the metadata and binding slices.
