---
id: DEF-2026-12-02-no-sql-server-capture-for-the-phase-3-fu
kind: def
state: resolved
status_text: resolved
title: No SQL Server capture for the Phase 3 functions
date: 2026-12-02
track: odbc
order: 362
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, while writing `docs/test-specs/phase-3/sql-bind-parameter.md`
- Observed: `tools/sqlserver-baseline` had no `SQLBindParameter` P/Invoke wrapper
  or bind-helper arguments, and the SQL Server container credentials were not
  available to the agent.
- Expected: the reference pages cited in the spec.
- Resolution (2026-12-11): the three P/Invoke wrappers already landed with the
  Phase 0 marker fixture; this slice adds the `SQLBindParameter` wrapper
  constants and the `ScenarioContext.BindParameter` arguments (input/output
  kind, optional null value pointer, optional indicator value, optional
  `BufferLength`). `dotnet run --project tools\sqlserver-baseline -c Release --
  functions --no-load` captured 22 new `bind_parameter_*` scenarios against SQL
  Server 2022 through the legacy `SQLSRV32` driver (version 10.00.26100) and
  regenerated `test-data/expected/function-baselines.json`. The capture is
  recorded in the spec's "Captured SQL Server scenarios" table; the differing
  expectations are the open entries below (the null indicator, output/data-at-
  execution, and `DecimalDigits`/`ColumnSize`).
- Capture note: the Driver Manager screens an unknown `ValueType` with `HY003`
  before the driver, although the reference assigns that check to the driver;
  `bind_parameter_unknown_value_type` is therefore recorded as flex/dm.
