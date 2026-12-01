---
name: odbc-test-author
description: Author SQL Server baseline scenarios and replay test specifications for flex-odbc before implementation. Use when adding or changing an ODBC entrypoint, phase, error path, or baseline expectation.
---

# Author ODBC tests before implementation

Use this skill before a coder implements an ODBC entrypoint or phase. You produce
captured SQL Server scenarios and a test spec; you do not implement driver
behavior.

## Rule of truth

The Microsoft ODBC Programmer's Reference is normative for semantics:
https://learn.microsoft.com/en-us/sql/odbc/reference/odbc-programmer-s-reference?view=sql-server-ver17

The checked-in SQL Server captures are the concrete test oracle:
`test-harness/data/expected/function-baselines.json` and
`test-harness/data/expected/*.csv`. If the reference and a capture conflict,
record it in `docs/deferred.md` and escalate to the user; never resolve it
silently.

## Non-negotiables

- Never hand-edit `function-baselines.json` or `data/expected/*.csv`.
- Do not edit `sdk/`, `proto/`, `samples/`, or `scripts/`; those belong to the
  coder. You may edit `tools/sqlserver-baseline/` only: the `Scenarios/`
  domain files, and — when the architect's plan for the phase requires it —
  the P/Invoke wrappers and context helpers in `Odbc32.cs`/
  `ScenarioContext.cs` (for example a `SQLWCHAR` surface for Phase 5).
- Do not create a git worktree yourself; worktree isolation is chosen by the
  architect that spawns you (roadmap D5). Sequential work happens in the
  main tree.
- One scenario per behavior: success, boundary, error, sequence, handle state,
  disconnect, invalid handle.
- Use `match` only for portable fields. Leave SQL Server message text and native
  errors unmatched.
- Keep state-reproduction steps as `role: "setup"`; the matcher skips them.
- Record enough in step `args` for a replay: the call's distinguishing inputs
  (kinds and lengths, never connection strings or credentials) and handle
  names.

## Before starting

1. Read the reference page for the target function.
2. Read `docs/deferred.md` for known capture/host deviations.
3. Read the matching domain file under `tools/sqlserver-baseline/Scenarios/`.
4. Read the existing scenario entries in
   `test-harness/data/expected/function-baselines.json`.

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
   `test-harness/src/functions.rs`.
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

7. Validate the checked-in fixture:

   ```powershell
   cargo test -p flex-odbc-test-harness -- --test-threads=1
   git diff --stat test-harness/data
   ```

8. Write `docs/test-specs/<phase>/<function>.md` using the template below.

## Test spec template

```markdown
# <Function> (<phase>)

## Reference
- <ODBC reference URL for the function>

## Scenarios
- <scenario name> - <what it proves>

## Expected outcomes
| Call | Return | SQLSTATE | Match |
|---|---|---|---|

## Replay plan
- `DriverApi` methods needed:
- Replay test location and scenario filter:
- Assertions: `step_matches`

## Conflicts / pending
- <spec vs capture conflict, or a pending replay dependency>
```

## Handoff report

Return: files changed; commands and results; scenario names and JSON diff; spec
path; pending replay dependencies; deferred/conflict items.
