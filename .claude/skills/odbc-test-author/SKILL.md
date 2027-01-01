---
name: odbc-test-author
description: Author SQL Server baseline scenarios and replay test specs before implementation.
---

# Author ODBC tests before implementation

Use this skill before a coder implements an ODBC entrypoint or phase. You produce
captured SQL Server scenarios and a test spec; you do not implement driver
behavior.

## Rule of truth

The Microsoft ODBC Programmer's Reference is normative for semantics:
https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

Fetch the target function's page once. Copy its Returns table, SQLSTATE table,
and applicable argument rules verbatim into the spec's Reference digest. Do
not fetch the page again in this session.

The checked-in SQL Server captures are the concrete test oracle only where the
reference is silent or explicitly leaves the behavior driver-defined:
`test-data/expected/function-baselines.json` and
`test-data/expected/query-baselines.json`. The `test-data/expected/*.csv`
files are generated human-readable views of the query baselines; tests read the
JSON, never the CSVs. A query case is authored in `expected/<case>.csv` with
`# name:` and `# query:` metadata lines. The reference decides behavior and
SQLSTATEs. If a capture contradicts the reference, record the deviation in
`docs/tracking/items/<YYYY-MM>/<id>.md` and proceed — an explicit `PENDING_REPLAY` entry, never the
host expectation — escalating only when the reference is genuinely ambiguous.

## Captured SQL is ANSI / ODBC standard

Replay runs against ANSI-only sidecars: the mock and the Rust, C#, and Java
samples implement standard SQL plus the ODBC escape sequences, never the SQL
Server dialect. A scenario or query case written in T-SQL therefore captures
SQL Server's behavior, not the behavior the sidecar must reproduce. Author the
SQL that a replayed call carries — scenario step text and a query case's
`# query:` line — in ANSI SQL and ODBC-standard syntax:

- Convert a SQL Server spelling to its ANSI/ODBC equivalent before capturing.
  For example: `SELECT TOP n` → `SELECT ... ORDER BY ... OFFSET 0 ROWS FETCH
  FIRST n ROWS ONLY`; `[identifier]` → `"identifier"`; `ISNULL(a, b)` →
  `COALESCE(a, b)`; `GETDATE()` → `CURRENT_TIMESTAMP`. ADR 0043 decision 2
  defines the only rewrite the host itself performs (ODBC escape unescaping);
  author the ANSI/ODBC form, not the T-SQL input.
- ODBC escapes (`{d ...}`, `{t ...}`, `{ts ...}`, `{fn ...}`, `{oj ...}`) are
  the standard form for their constructs and are in scope; sidecars must accept
  them. Do not unwrap or spell around them.
- Spell a type in its ANSI/ODBC form, not the server's. `BOOLEAN` is the ANSI
  name for ODBC `SQL_BIT`, and `TIMESTAMP` for `SQL_TIMESTAMP`; `SQL_BIT` is an
  ODBC type code, not a SQL type name. `{ts '...'}` gives the timestamp form
  (`TIMESTAMP '...'`). Where the capture server has no ANSI spelling — SQL
  Server has no `BOOLEAN`, and its `TIMESTAMP` is `ROWVERSION` (binary) —
  `{fn CONVERT(expr, SQL_BIT)}` unwraps to the non-ANSI `CONVERT(expr,
  SQL_BIT)` (ADR 0043 decision 2), which is sidecar-owned; a boolean conversion
  therefore has no portable capture form and is not captured (host unit test
  plus mock-sidecar wire test, below).
- A server type name is allowed only in capture-side setup/DDL (a table column
  cannot be declared with an escape) or where the server has no ANSI/ODBC
  spelling at all. Say why in the spec.
- T-SQL is allowed in a `role: "setup"` step that establishes capture state:
  the matcher skips it, so it is never replayed.

A construct with no ANSI/ODBC equivalent that the capture server accepts is not
captured at all. Its behavior is host pass-through, which ADR 0017 §2 makes the
host's contract: text the normalizer does not recognize is forwarded unchanged.
Record it under "Conflicts / pending" with the exact statement and hand it to
the architect for two tests instead of a baseline:

- a host unit test showing the normalizer leaves the text unchanged; and
- a mock-sidecar wire test showing the query reaches the sidecar byte for byte.

Never capture a non-convertible statement and list it in `PENDING_REPLAY`; that
entry means "the host deviates from a valid capture," which is a different
claim.

This applies to new and revised scenarios and query cases. Existing captures
stay as they are until their scenario is touched; do not launch a recapture
sweep on your own.

## Non-negotiables

- Never hand-edit `function-baselines.json`, `query-baselines.json`, or the
  `test-data/expected/*.csv` rows.
- Captured SQL is ANSI/ODBC standard; a non-convertible construct is a
  pass-through unit/mock test, never a capture (see above).
- Do not edit `sdk/`, `proto/`, `samples/`, or `scripts/`; those belong to the
  coder. You may edit `tools/sqlserver-baseline/` — the `Scenarios/` domain
  files, and, when the architect's plan for the phase requires it, the P/Invoke
  wrappers and context helpers in `Odbc32.cs`/`ScenarioContext.cs` (for example
  a `SQLWCHAR` surface for Phase 5). Test fixtures are also yours: the
  `REQUIRED_SCENARIOS` list, `docs/test-specs/`, and the query-case metadata in
  `test-data/expected/<case>.csv`.
- Work in the task worktree and branch the architect provides (ADR 0045 D5);
  do not create or switch worktrees yourself.
- Do not merge red tests or commit an `#[ignore]` placeholder; when replay
  depends on a later phase, record the pending assertion in the spec.
- One scenario per behavior: success, boundary, error, sequence, handle state,
  disconnect, invalid handle.
- Use `match` only for portable fields. Leave SQL Server message text and native
  errors unmatched.
- Keep state-reproduction steps as `role: "setup"`; the matcher skips them.
- Record enough in step `args` for a replay: the call's distinguishing inputs
  (kinds and lengths, never connection strings or credentials) and handle
  names.
- Bound every wait. A test that opens a listener or spawns a child must wait
  with a deadline (`connect_timeout`, `recv_timeout`, `try_wait` plus a
  deadline, or a helper such as `wait_for_lines`), and must kill and reap the
  child in a drop guard. An unbounded wait wedges the whole gate and leaves the
  test binary holding the build output.
- A fix that only raises a timeout must name the race it closes; otherwise fix
  the race.

## Classifying scenarios for replay

Every `ScenarioDefinition` carries `replay` and `portability` values that
decide how the harness treats it. `test-harness/src/function_baseline_replay/mod.rs` replays
`replay == "flex" && portability == "portable"` scenarios only:

- **`replay`**: `"flex"` when flex-odbc will exercise this behavior;
  `"capture-only"` when the assertion depends on the server (SQL syntax
  errors like `42S02`, native errors, server message text).
- **`portability`**: `"portable"` when the captured behavior is the driver's
  own; `"dm"` when the Driver Manager produces it before the driver sees the
  call (invalid handle, null output pointer, use after free) — those are
  reference-only and never replay; `"server"` for capture-only scenarios.

The `origin` field is advisory only — its capture heuristic mislabels
Driver-Manager diagnostics as `driver`.

Enforcement is mechanical, not assumed — the harness tests fail otherwise:

- A call name the replay runner does not know fails
  `catalog_calls_are_known`; a call it knows but cannot execute makes the
  scenario pending until the entrypoint lands.
- Every flex/portable scenario must be replayed green or pending with a
  reason: `every_flex_portable_scenario_is_replayed_or_pending` and
  `pending_entries_name_real_flex_portable_scenarios` enforce the
  `PENDING_REPLAY` table in `test-harness/src/function_baseline_replay/policy.rs`.
- `replayable_scenarios_are_the_expected_set` pins the exact set that replays
  today. A new scenario whose calls are all mapped changes that set, so the
  test fails until you classify it deliberately:
  - green against the mock (run
    `cargo test -q -p flex-odbc-test-harness -- --test-threads=1`, which
    builds the mock) → add it to the golden list;
  - red because of a real capture/host deviation → add it to `PENDING_REPLAY`
    with the deviation reason, record the deviation in `docs/tracking/items/<YYYY-MM>/<id>.md`,
    and leave the golden list unchanged;
  - never make a deviation pass by deleting a `match` field — the match policy
    is part of the captured contract.

Explicit `PENDING_REPLAY` entries are re-validated, not just listed: the
conformance suite replays every entry and requires it to still fail. The
moment an entry's scenario goes green (the awaited entrypoint landed, or the
deviation was resolved), the staleness test names the entry and it must be
removed in the same commit.

State the outcome for every scenario in the spec's replay plan, so the coder
knows which `PENDING_REPLAY` entries to move out when implementing.

## Before starting

1. Fetch the Microsoft reference page for the target function once, and copy
   the Returns table, SQLSTATE table, and applicable argument rules verbatim
   into the spec's Reference digest.
2. Search `docs/tracking/items/` for this function. Search
   `test-harness/src/function_baseline_replay/policy.rs` for `PENDING_REPLAY`. Read
   only the matching sections (`Grep` or `Select-String -Context`, then `Read`
   with `offset` and `limit`). Never read `docs/archive/` or
   `function_baseline_replay/policy.rs` whole.
3. Search the matching file under `tools/sqlserver-baseline/Scenarios/`. Read
   only the scenarios you will change.
4. Extract only this function's scenarios from
   `test-data/expected/function-baselines.json` (by scenario name). Do not
   print or read the file whole.

## Steps

0. Capture needs a reachable SQL Server. The tool uses container
   `sql_server_dev` on `localhost,1433` by default and can create or start it
   (SA password from `MSSQL_SA_PASSWORD`, `FLEX_ODBC_BASELINE_PASSWORD`, or
   the container's environment). If `functions --no-load` cannot connect, run
   the `load` command first — it creates and starts the container.
1. Add `ScenarioDefinition` entries to the domain file:
   `EnvironmentScenarios.cs`, `ConnectionScenarios.cs`,
   `StatementScenarios.cs`, `MetadataScenarios.cs`, or `FetchScenarios.cs`.
   Add to the end of the domain list unless the architect says otherwise;
   `Catalog.cs` fixes the baseline order.
2. Add each scenario name to `REQUIRED_SCENARIOS` in
   `test-harness/src/function_baselines.rs`.
3. Build the tool:

   ```powershell
   dotnet build tools\sqlserver-baseline\SqlServerBaseline.csproj -c Release --nologo
   ```

4. Capture one scenario while iterating (the database must already be loaded):

   ```powershell
   dotnet run --project tools\sqlserver-baseline -c Release -- functions --no-load `
     --scenario <name> --out "$env:TEMP\odbc\<name>.json"
   ```

5. Review the JSON: return code, SQLSTATE, `match` fields, unique step ids, no
   credentials, and no server-specific text asserted.
6. Capture the full baseline:

   ```powershell
   dotnet run --project tools\sqlserver-baseline -c Release -- functions --no-load
   ```

7. Validate the checked-in fixture, including the replay classification:

   ```powershell
   cargo test -q -p flex-odbc-test-harness -- --test-threads=1
   git diff --stat test-data
   ```

   The harness tests fail if a flex/portable scenario is neither replayed
   nor pending (see "Classifying scenarios for replay").

8. Write `docs/test-specs/<phase>/<function>.md` using the template below.
   One line per scenario. Keep the expected-outcomes table and the replay plan.

### Query cases

Query cases are authored in `test-data/expected/<case>.csv` with
`# name:` and `# query:` metadata; the rows below the header are generated, so
never hand-edit them. Regenerate the machine oracle and the CSV views with:

```powershell
dotnet run --project tools\sqlserver-baseline -c Release -- queries --no-load
```

To iterate on one case without touching the checked-in output, pass both
`--case <file stem>` and `--queries-out <scratch path>`; the CSV view is written
beside that JSON, and the checked-in JSON/CSVs are left alone. Then run the
harness and conformance tests as in step 7.

## Test spec template

```markdown
# <Function> (<phase>)

## Reference
- <ODBC reference URL for the function>

## Reference digest
Verbatim from the page above. Do not paraphrase.

### Returns
<Returns table>

### SQLSTATE
<SQLSTATE table>

### Argument rules
- <applicable argument rules only>

## Scenarios
- <scenario name> - <what it proves>

## Expected outcomes
| Call | Return | SQLSTATE | Match |
|---|---|---|---|

## Replay plan
- `DriverApi` methods needed:
- Replay test location and scenario filter:
- `PENDING_REPLAY` entries this spec adds or removes (with reasons):
- Assertions: `step_matches`

## Conflicts / pending
- <spec vs capture conflict, or a pending replay dependency>
```

## Handoff report

40 lines or fewer. No plan recap. No pasted logs or diffs — failing test names
and the first error line only. Include: files changed; commands and pass/fail;
scenario names; spec path; pending replay dependencies; deferred or conflict
items.
