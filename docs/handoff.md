# Session handoff

**How to use this file:** start a new session and say
“Read `docs/handoff.md` and follow it.” This file is not auto-loaded like
`CLAUDE.md`; name it explicitly in the first message.

**Repo:** `C:\Users\xsgao\repos\flex-connect\flex-odbc`
**Branch:** `main` — start from the current tip; the working tree should be
clean.

## Where things stand

The user's six-task vertical plan is **complete and merged**:

| # | Task | PR |
|---|---|---|
| 1 | Object-model foundation (`ResultSet`/`Cursor`, implicit descriptors, `SQL_HANDLE_DESC`) | #46 |
| 2 | `SQLNumResultCols` | #47 |
| 3 | `SQLDescribeCol` | #48 |
| 4 | `SQLColAttribute` | #49 |
| 5 | `SQLRowCount` | #50 |
| 6 | `SQLBindCol` (column-wise) | #51 |

Also merged: the ODBC 3.x interval C identifiers fix (#52), the Phase 2
ledger/docs updates, the first DM compatibility findings (#57), the
`client-simulator` tool and Power BI Import fixture (#58), and the rename to
`client-simulator` (#59).

**Implemented surface:** 86 exports — lifecycle, connect/disconnect (including
the wide `SQLDriverConnectW` and `SQLConnectW`), `SQLSetEnvAttr`, `SQLGetEnvAttr`, `SQLPrepare`, `SQLPrepareW`, `SQLExecDirect`, `SQLExecDirectW`, `SQLExecute`, `SQLFetch`,
`SQLBindCol`, `SQLBindParameter`, `SQLGetData`, `SQLNumResultCols`,
`SQLDescribeCol`, `SQLDescribeColW`, `SQLColAttribute`, `SQLColAttributeW`, `SQLRowCount`, `SQLNumParams`,
`SQLGetDescField`, `SQLGetDescFieldW`, `SQLGetDescRec`, `SQLSetDescField`, `SQLSetDescFieldW`, `SQLSetDescRec`, `SQLCopyDesc`, `SQLGetTypeInfoW`, `SQLTables`, `SQLTablesW`, `SQLColumns`, `SQLColumnsW`, `SQLColumnPrivileges`, `SQLColumnPrivilegesW`, `SQLPrimaryKeys`, `SQLPrimaryKeysW`, `SQLForeignKeys`, `SQLForeignKeysW`, `SQLStatistics`, `SQLStatisticsW`, `SQLSpecialColumns`, `SQLSpecialColumnsW`, `SQLProcedures`, `SQLProcedureColumns`, `SQLProcedureColumnsW`, `SQLProceduresW`, `SQLTablePrivileges`, `SQLTablePrivilegesW`, `SQLCloseCursor`, `SQLSetCursorName`, `SQLSetCursorNameW`, `SQLGetCursorName`, `SQLGetCursorNameW`, `SQLNativeSql`, `SQLNativeSqlW`, `SQLFreeStmt`,
`SQLCancel`, `SQLCancelHandle`, `SQLSetStmtAttr`,
`SQLGetStmtAttr`, `SQLSetConnectAttr`, `SQLGetConnectAttr`, `SQLEndTran`, `SQLSetStmtAttrW`,
`SQLGetStmtAttrW`, `SQLSetConnectAttrW`, `SQLGetConnectAttrW`, `SQLGetDiagField`,
`SQLGetDiagFieldW`, diagnostics. ANSI
entrypoints plus the wide `SQLDriverConnectW`, `SQLConnectW`, `SQLExecDirectW`, `SQLPrepareW`, `SQLGetDiagRecW`, `SQLDescribeColW`, `SQLColAttributeW`, `SQLGetDiagFieldW`, `SQLGetInfoW`, `SQLTablesW`, `SQLColumnsW`, `SQLGetTypeInfoW`, `SQLSetConnectAttrW`, `SQLGetConnectAttrW`, `SQLSetStmtAttrW`, `SQLGetStmtAttrW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`, `SQLSpecialColumnsW`, `SQLStatisticsW`, `SQLProceduresW`, `SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW`, `SQLGetDescFieldW`, `SQLSetDescFieldW`, `SQLGetDescRecW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW`, and `SQLColumnPrivilegesW`; `SQL_C_WCHAR` is a supported C
target. Phases 0–4 are **done** in the roadmap ledger; the ANSI attributes
landed and thirty Phase 5 wide entrypoints (`SQLDriverConnectW`, `SQLConnectW`,
`SQLExecDirectW`, `SQLPrepareW`, `SQLGetDiagRecW`, `SQLDescribeColW`,
`SQLColAttributeW`, `SQLGetDiagFieldW`, `SQLGetInfoW`, `SQLTablesW`,
`SQLColumnsW`, `SQLGetTypeInfoW`, `SQLSetConnectAttrW`, `SQLGetConnectAttrW`,
`SQLSetStmtAttrW`, `SQLGetStmtAttrW`, `SQLPrimaryKeysW`, `SQLForeignKeysW`,
`SQLSpecialColumnsW`, `SQLStatisticsW`, `SQLProceduresW`, `SQLSetCursorNameW`, `SQLGetCursorNameW`, `SQLNativeSqlW`, `SQLGetDescFieldW`, `SQLSetDescFieldW`, `SQLGetDescRecW`, `SQLProcedureColumnsW`, `SQLTablePrivilegesW`, and `SQLColumnPrivilegesW`) are in place; the
reference W-list is complete, and the descriptor record form `SQLSetDescRec`
has no wide form. Bound input parameters execute end to end: the host
snapshots the APD, converts each value to its bound SQL type, and sends
`repeated Parameter` with `SQLExecDirect`/`SQLExecute` (ADR 0004); the mock and
all three CSV samples substitute each marker. The function replay against the
mock is **549 passed, 30 pending, 0 failed**; the pending entries are known
capture/host deviations recorded in `docs/deferred.md`.

**Not implemented / explicitly deferred:**
- `SQLMoreResults`.
- `SQLSetDescRec` has no wide form (no reference W page, no `odbc32.dll`
  export); direct replay normalizes W→ANSI.
- Output parameters, data-at-execution, character-to-timestamp/decimal
  conversions, and date/time SQL parameter targets (`HYC00`).
- Row-wise/array binding, bind offsets, descriptor field API, DML row counts,
  scrollable/positioned fetch, bookmarks, `SQLDriverConnect` prompting.
  `SQLSetStmtAttr` records and reads back these attributes but rejects the
  behavior with `HYC00`.
- Cancellation/timeouts (#1, ADR 0002) and idle shutdown (#22).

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
- **Sidecar config:** the driver key's `SidecarCommand` points at
  `target\debug\rust-sidecar.exe`; direct replay creates a throwaway HKCU driver
  key and sets `FLEX_ODBC_ODBCINST_ROOT`/`FLEX_ODBC_SAMPLE_DATA` via
  `SidecarConfig`. There is no `driver.properties`.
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

1. **Capture Power BI DirectQuery** with the ODBC connector and replay it with
   `client-simulator`; it probes the attribute surface the Import fixture
   already models and shows which `SQL...W` entrypoints a real client calls
   first.
2. **Phase 5 wide entrypoints** are the next implementation block. The ANSI
   surface is complete: the driver reports `SQL_DRIVER_NAME`, `SQL_DRIVER_VER`,
   `SQL_DRIVER_ODBC_VER`, `SQL_DBMS_NAME`/`SQL_DBMS_VER` (forwarded to the
   sidecar), the single activity limit, `SQL_GETDATA_EXTENSIONS`, and its
   supported-function surface; `SQLGetTypeInfo` builds a host-local basic-type
   catalog; `SQLTables`/`SQLColumns` forward the filters and install the catalog
   result; the statement and connection attributes land host-local acceptance,
   defaults, substitution (`01S02`), and `SQL_ATTR_MAX_ROWS` enforcement; and
   bound input parameters execute end to end (ADR 0004). The next functions are
   the `SQL...W` forms of the character-bearing exports with UTF-16 conversion
   and `SQL_C_WCHAR` truncation, one function per branch, plus `SQLMoreResults`
   returning `SQL_NO_DATA`.
3. **Cancellation and timeouts** (#1, ADR 0002) need the ADR decision and the
   issue scope agreed: cancel frames behind `supports_cancel`, `SQLCancel` plus
   the DM-required `SQLCancelHandle` decision, and a reader dispatcher so a hung
   sidecar does not block every caller.
4. **DM tier** (`scripts/test-dm.ps1`, provisioned CI) after the wide surface;
   re-run the Power BI fixtures with `--dm --dsn flex-odbc-trace`. The DM's 2.x
   classification is **not** yet fixed: the pre-connect probe and the 3.x-path
   `SQLExecDirect` crash are **deferred** in `docs/deferred.md` (user decision),
   so the DM tier stays diagnostic and flex-odbc remains classified 2.x until
   the wider Phase 5 surface lands.

## Guardrails / process

- One ODBC function per branch/PR. The tester's fixture commit precedes the
  implementation commit; the coder does not edit expectations; the reviewer
  reads/tests only. The architect commits and opens PRs; do not push or merge
  without the user's explicit go. Keep merged PRs; deleting the branch is fine.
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
6. Ask the user which of the remaining blocks to take next: the remaining
   reference W-list functions, `SQLPrimaryKeys`/`SQLForeignKeys`, or the IPC
   work (#1 timeouts/cancellation, #22 idle shutdown); also whether they want to
   capture DirectQuery.
