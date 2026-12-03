# Session handoff

**How to use this file:** start a new session and say
“Read `docs/handoff.md` and follow it.” This file is not auto-loaded like
`CLAUDE.md`; name it explicitly in the first message.

**Repo:** `C:\Users\xsgao\repos\flex-connect\flex-odbc`
**Branch:** `main` — start from the current tip; the working tree should be
clean.

## Where things stand

Roadmap phases 0–4 are **complete and merged**:

- Phases 0–2: lifecycle, connect/disconnect, prepare/execute, fetch,
  `SQLBindCol`, `SQLGetData`, and the host-local metadata surface
  (`SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLRowCount`).
- Phase 3: `SQLBindParameter`, `SQLNumParams`, and sidecar-backed
  `SQLDescribeParam`. Bindings are host-local APD state; bound values are not
  sent at execute, `SQLNumParams` reports 0 until a sidecar answers the real
  marker count, and the CSV samples answer `HYC00` to `SQLDescribeParam` until
  they parse markers. These caveats are in `docs/deferred.md`.
- Phase 4: `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLTables`, and
  `SQLColumns`. `SQLTables`/`SQLColumns` forward the filters to the sidecar and
  install the catalog result; later pages use the shared `fetch` path.

**Implemented surface:** 32 exports — lifecycle, connect/disconnect,
`SQLSetEnvAttr`, `SQLPrepare`, `SQLExecDirect`, `SQLExecute`, `SQLFetch`,
`SQLBindCol`, `SQLBindParameter`, `SQLGetData`, `SQLNumParams`,
`SQLDescribeParam`, `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`,
`SQLRowCount`, `SQLGetInfo`, `SQLGetFunctions`, `SQLGetTypeInfo`, `SQLTables`,
`SQLColumns`, `SQLCloseCursor`, `SQLFreeStmt`, and diagnostics. ANSI entrypoints
only; `SQL_C_WCHAR` is a supported C target. The function replay against the
mock is **212 passed, 4 pending, 0 failed**. The four explicit pending entries
are known capture/host deviations (`set_env_attr_invalid_attribute`,
`connect_empty_connection_string`, `diag_rec_iteration`, and
`get_data_null_repeated`); the first three need a behavior decision, and the
last is a queued `SQLGetData` fix that takes the replay to 213/3.

**Not implemented / explicitly deferred:**
- Phase 5: `SQLSetConnectAttr`/`SQLSetStmtAttr`, and all `SQL...W` entrypoints.
  The DM still classifies flex-odbc as ODBC 2.x.
- Parameter execution: sending bound values to the sidecar, output
  parameters/data-at-execution, the real `SQLNumParams` count, and marker
  parsing/substitution in the three samples.
- `SQLMoreResults`, `SQLPrimaryKeys`, `SQLForeignKeys`, and the other catalog
  functions with no capture.
- Row-wise/array binding, bind offsets, the descriptor field API, DML row
  counts, scrollable/positioned fetch, bookmarks, and `SQLDriverConnect`
  prompting.
- Catalog malformed-reply `HY000` hardening, CP_ACP DBCS truncation,
  surrogate-pair-aware `SQL_C_WCHAR` truncation, and the `SQLGetData`
  argument-validation deviations.

## Read first

- `CLAUDE.md` — roles, spec precedence (ODBC 3.5), invariants, guardrails
- `docs/roadmap.md` — read the section for the target phase (and Decisions or
  the ledger row when the task needs them). Do not read the file whole.
- `docs/adr/0001-sidecar-per-environment.md`,
  `0002-ipc-concurrency-cancellation.md`,
  `0003-odbc-object-model.md`
- `docs/deferred.md` — search for the target function and `PENDING_REPLAY`;
  do not read the file whole
- `.claude/skills/odbc-test-author/SKILL.md` and the `odbc-tester`,
  `odbc-coder`, `odbc-reviewer` agents
- `tools/client-simulator/README.md` and
  `docs/test-specs/phase-4/power-bi-import-trace.md`
- `DEVELOPMENT.md` — test tiers/counts; `BUILD.md` — prerequisites

## Environment state to verify (do not assume it is correct)

- **Shell:** PowerShell for cargo and git on Windows. The `link` rule is in
  `CLAUDE.md`.
- **SQL Server:** Docker container `sql_server_dev` (SQL Server 2022) at
  `localhost,1433`, database `flex_odbc_test` (`customers`, `orders`). The SA
  password is in the container's `MSSQL_SA_PASSWORD` (or
  `FLEX_ODBC_BASELINE_PASSWORD`); never commit it. User `sa`.
- **ODBC tracing (user-level):** `HKCU\SOFTWARE\ODBC\ODBC.INI\ODBC` has
  `Trace=1`, `TraceFile=%TEMP%\SQL.LOG`. Power BI Desktop uses the ODBC
  connector, not its SQL Server connector (TDS bypasses the DM).
- **flex-odbc registration:** the user registered the machine-wide driver
  `flex-odbc` → `target\release\flex_odbc.dll` and DSN `flex-odbc-trace`
  (HKLM). The legacy `sql_docker_container` user DSN uses `SQLSRV32.dll` — that
  driver has no `Encrypt`/`TrustServerCertificate` options; do not add them.
- **Sidecar config:** `%TEMP%\flex-trace\driver.properties` points at
  `target\debug\rust-sidecar.exe`; direct replay sets
  `FLEX_ODBC_CONFIG`/`FLEX_ODBC_SAMPLE_DATA` via `SidecarConfig`.
- **Raw Power BI trace:** `%TEMP%\SQL.LOG` (11.5 MB, local, not committed). The
  final Import sessions are `7250-48a4` (orders) and `18f4-66cc` (customers).
  The checked-in fixture is derived from it.
- **DM demo:** `%TEMP%\flex-trace\demo` is a P/Invoke `odbc32` diagnostic, not
  part of the repo.

## What the Power BI Import trace showed

Checked-in fixture: `test-data/power-bi/import/power-bi-import.json`
(2 sessions, 228 steps, deterministic; `capturedWith.tool =
client-simulator/1`).

Direct replay (`client-simulator`) against the Rust sample, the mock, or the
release DLL:

```
PASS 220 (53 unasserted: captured EXIT lost)  DIFF 0  PENDING 8  FAIL 0
```

- The trace is lossy: 53 supported calls lost their ENTER/EXIT record and are
  executed but not asserted; the summary and docs state this.
- PENDING is the remaining Phase 4/5 gap: 2 `SQLSetConnectAttrW`,
  2 `SQLSetStmtAttrW`, 2 `SQLMoreResults`, and 2 DM-only
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)`. The two captured
  `SQLGetFunctions` probes now execute directly.
- Power BI Import is Unicode-first (`...W`), uses `SQLGetData` only (no
  `SQLBindCol`), and probes `SQLGetInfo`/`SQLGetFunctions`/attributes before
  fetching.
- The fixture maps the captured quoted/three-part SQL to the samples'
  `CustomerTypes`/`OrderTypes` queries (`sampleSql`); the original SQL is kept
  for the report.
- DirectQuery is **not captured** yet; the tool/schema are ready for a second
  fixture under `test-data/power-bi/direct-query/`.

DM compatibility findings (details in `docs/deferred.md`, traces in
`%TEMP%\flex-trace\`):

1. The DM classifies flex-odbc as ODBC 2.x and remaps `SQL_C_TYPE_TIMESTAMP`
   (93) to C type 11 → `HY003`. ANSI `SQLGetInfo` alone does **not** fix it:
   the DM probes `SQLGetInfo(SQL_DRIVER_ODBC_VER)` on the allocated-but-
   unconnected DBC, the host returns the reference's `08003`, and the DM falls
   back to 2.x. A scratch build that answers driver info pre-connect makes the
   DM classify 3.x (`"03.52"`, no warning) but the first `SQLExecDirect` then
   faults inside `odbc32.dll` before the driver is entered. Both findings and
   the required follow-up (native stack; likely attributes/wide entrypoints)
   are in `docs/deferred.md`.
2. The DM screens cursor sequencing (`SQLCloseCursor` before a new execute;
   otherwise `24000` before the driver is called).
3. The DM uses Unicode entrypoints internally and thunks to our ANSI exports.

## Recommended next steps

1. **Parameter execution end-to-end** is the natural Phase 3 completion:
   send the APD bindings on `execute`/`exec_direct`, substitute markers in the
   mock and the three samples, and return the real `SQLNumParams` count. It
   changes the wire protocol, so it needs an ADR and the user's go.
2. **Phase 5 attributes and wide entrypoints** remain the required Windows
   path. `SQLSetConnectAttr`/`SQLSetStmtAttr` and `SQLSetConnectAttrW`/
   `SQLSetStmtAttrW` are what the Power BI trace still reports pending; the DM
   classification needs the wider surface. User go required.
3. **Capture Power BI DirectQuery** with the ODBC connector and replay it with
   `client-simulator`; this reveals whether parameter execution is needed.
4. **DM tier** (`scripts/test-dm.ps1`, provisioned CI) after the remaining
   Phase 4/5 surface; re-run the Power BI fixtures with
   `--dm --dsn flex-odbc-trace`.

## Guardrails / process

- One ODBC function per branch/PR (the Phase 3 parameter surface is the
  recorded exception). The tester's fixture commit precedes the implementation
  commit; the coder does not edit expectations; the reviewer reads/tests only.
  The architect commits and opens PRs; do not push or merge without the user's
  explicit go. Keep merged PRs; deleting the branch is fine.
- Never hand-edit `test-data/expected/*.json`/`*.csv`; capture with
  `tools/sqlserver-baseline`. Power BI fixtures live under `test-data/power-bi/`
  and must not be mixed with the golden baselines.
- Add tests for new behavior; run `--test-threads=1` for suites that mutate
  process-global env.
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D
  warnings`, `.\scripts\test.ps1` are the D3 gate.

## First actions in the new session

1. `git status -sb` and `git log --oneline -8`.
2. Run `.\scripts\test.ps1` only when the worktree or `HEAD` differs from the
   last green run (CI on that commit, or a gate you already recorded). A clean
   tree at a known-green commit skips the gate; say that it still applies.
3. Run the client simulator:

   ```powershell
   cargo run -p client-simulator -- replay `
     --fixture test-data\power-bi\import\power-bi-import.json `
     --direct --library --sidecar "target\debug\rust-sidecar.exe" --summary
   ```

   Expected: `PASS 220 (53 unasserted)`, `DIFF 0`, `PENDING 8`, `FAIL 0`.
4. `cargo test -p client-simulator -- --test-threads=1`.
5. Check whether `%TEMP%\SQL.LOG` and the flex-odbc DSN are present; the DM
   mode skips cleanly when the DSN is absent.
6. Ask the user for the go on parameter execution, the Phase 5 attributes
   (`SQLSetConnectAttr`/`SQLSetStmtAttr`), or wide entrypoints, and whether
   they want to capture DirectQuery alongside them.
