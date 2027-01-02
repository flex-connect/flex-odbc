# client-simulator

Replay a captured ODBC application trace against flex-odbc without writing a
new test program for each application.

- `extract` parses a Windows Driver Manager (`odbc32.dll`) `SQL.LOG` trace,
  keeps a compact per-connection call sequence, and writes a credential-free
  JSON fixture.
- `replay` drives flex-odbc with the captured calls, directly (linked library
  or built DLL) or through the Driver Manager, and reports PASS / DIFF /
  PENDING / FAIL per call.

Quick start (see [CLI](#cli)):

```powershell
cargo run -p client-simulator -- replay --scenario power-bi-import --direct --library
```

Scenarios are named fixtures in `tools/client-simulator/power-bi/scenarios.json`:
Power BI Desktop's Import-mode load of `customers` and `orders`
(`power-bi-import`), its DirectQuery analytics workload
(`power-bi-direct-query`, nine parameterized aggregate statements), and the
distilled DirectQuery catalog fixture (`power-bi-direct-query-catalog`). Each
scenario replays in its own process, so scenarios can run in parallel without
sharing the process-global sidecar configuration.

## Capture recipe

1. In Power BI Desktop, choose **Get Data → ODBC** and point the connector at
   the SQL Server DSN used for the baseline database.
2. Enable ODBC tracing (the 64-bit ODBC Data Source Administrator → Tracing) and
   clear `%TEMP%\SQL.LOG`.
3. Perform the Import load (or DirectQuery flow).
4. Disable tracing and keep `%TEMP%\SQL.LOG` locally. **Do not check the raw
   trace in**: it is large, machine-specific, and interleaved with other
   processes.
5. Extract the fixture:

   ```powershell
   cargo run -p client-simulator -- extract `
       --trace "$env:TEMP\SQL.LOG" `
       --out tools\client-simulator\power-bi\import\power-bi-import.json
   ```

The extractor selects the **last two sessions that execute a table SELECT**
unless `--sessions` or `--thread` is given; `--sessions last-table-selects`
names that heuristic. The catalog fixture was extracted with
`--sessions 68dc-3d10,1d78-701c,be4-1f34` and distilled by the coalescing rule
in `docs/test-specs/phase-4/power-bi-directquery-trace.md`.

## Scenarios

`tools/client-simulator/power-bi/scenarios.json` is the scenario registry
(`schemaVersion` 1, `scenarios` entries with `name` and `fixture`). Fixture
paths resolve relative to the manifest; names are unique and every fixture must
exist. `client-simulator scenarios` lists the validated entries.

`scripts/replay-scenarios.ps1` builds the simulator and mock once, then runs
`client-simulator.exe replay --scenario <name>` once per scenario (one OS
process each). `-Parallel` starts them together, `-Scenario <name>` restricts
the run, `-Manifest <path>` selects another registry, and every run writes
`.local\client-simulator\<name>.log`.

## CLI

```text
client-simulator extract --trace <SQL.LOG> [--thread <id>]... \
    [--sessions last-table-selects|<id>[,<id>...]] [--application <name>] \
    [--mode <name>] --out <fixture.json>

client-simulator replay --scenario <name> [--manifest <path>] \
    (--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
    [--summary] [--strict] [--check-data]

client-simulator replay --fixture <fixture.json> \
    (--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
    [--summary] [--strict] [--check-data]

client-simulator replay --fixture <fixture.json> --dm --dsn <name> \
    [--test-trust-dll <dll> --test-trust-roots <pem>] \
    [--summary] [--strict] [--sample-sql]

client-simulator scenarios [--manifest <path>]
```

Direct mode is hermetic. With `--scenario`, `--sidecar` defaults to the mock
`target\debug\flex-odbc-mock-sidecar.exe`; with `--fixture` it defaults to
`target\debug\rust-sidecar.exe`. `--sidecar` may be repeated; the replay runs
once per command and fails if any run does. `--fixture` and `--scenario` are
mutually exclusive. With `--direct --dll`, the DLL must be built with the
`test-trust-roots` feature (`cargo build -p flex-odbc --features test-trust-roots
--target-dir target\test-dll`); a DLL without the seam fails with
`test trust seam absent`.

With `--dm`, `--test-trust-dll` and `--test-trust-roots` work as in the
[test harness](../../test-harness/README.md#tiers-and-flags); without them the
driver trusts the Windows system store.

- `--summary` prints only the summary block: backend, a `capture:` line when
  more than one session was replayed, the counts, grouped pending functions,
  and the known-missing list.
- `--strict` makes a DIFF fail the process (PENDING never fails).
- `--sample-sql` makes DM mode use the fixture's sample-catalog mapping where
  one exists (the CI e2e job passes it for the CSV sample catalog).
- `--check-data` compares `SQLGetData` indicator/text with the capture.

## Fixture schema

A fixture has `schemaVersion` 1, `capturedWith` (tool, application, mode,
driver, driverVersion, dbms), `knownMissingFunctions`, and `sessions` (each
with `name`, `process`, `thread`, and `steps`). A step has `id`, `call`, `args`,
and `expect` (`returnCode`, `returnName`); `SQLExecDirectW` carries `sql` and,
for the simple import shape, `sampleSql`.

- Handles are symbolic (`env`, `dbc`, `stmt`, or numbered variants); raw
  addresses are never stored and `Fixture::validate` rejects them. The
  connection string is always `******`.
- `knownMissingFunctions` lists functions the extractor observed in the raw
  trace that direct replay could not dispatch at extraction time. The checked-in
  Import fixture predates the catalog and `SQLMoreResults` markers.
- A step with no `returnCode` is one whose `ENTER` or `EXIT` line the trace
  lost; the replay still executes it and reports PASS if it succeeds.
- `synthesized: true` marks an allocation the trace lost entirely (the
  customers session is missing its DBC allocation); the extractor inferred it
  from the handles later calls use and inserted a `SQLAllocHandle` step.
- `dmOnly: true` marks a call the trace saw the Driver Manager handle. Direct
  replay keeps `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` PENDING because the
  pooling state never reaches the driver. `SQLGetFunctions` is also
  DM-implemented, but the driver exports it, so direct replay executes it once
  the direct backend supports it; DM mode executes both as captured.

## Parameter bindings

The extractor turns every captured `SQLBindParameter` into a step. The DM trace
prints the value pointer (`PTR 0x...`), not the bytes it points to, so the
fixture carries a **synthesized** typed value: `SQL_C_SLONG` (-16) →
`{"integer": 0}` (4 bytes), `SQL_C_DOUBLE` (8) → `{"double": 0.0}` (8 bytes),
`SQL_C_TYPE_TIMESTAMP` (93) → `{"timestamp": "2023-01-01T00:00:00"}` (16
bytes). These are the C types the captured DirectQuery binds use with
`SQL_PARAM_INPUT`; any other C type fails extraction. The step records
`parameter`, `inputOutputType`(+Name), `valueType`(+Name), `parameterType`
(+Name), `columnSize`, `decimalDigits`, `bufferLength`, and the typed `value`;
`Fixture::validate` requires those fields, a 1-based parameter number, and a
value variant that matches `valueType`. Direct replay builds the retained bind
buffer from the value and dispatches through the harness's
`bind_parameter_value`; `SQLBindParameter` and `SQLMoreResults` are both marked
`direct`.

## SQL mapping

Power BI sends quoted, three-part SQL
(`select "order_id", ... from "flex_odbc_test"."dbo"."orders"`). The sample
catalogs intentionally do not accept it. The fixture keeps the captured text in
`args.sql` (the trace's CRLF escapes normalized to spaces, with the NTS NUL
removed) and adds `args.sampleSql` **only** for the exact simple import shape:
one `SELECT` (optionally `TOP n`) of the table's complete column list from one
three-part `"<catalog>"."dbo"."<table>"` name. The mapped queries are in
[power-bi-import-trace.md](../../docs/test-specs/phase-4/power-bi-import-trace.md#sql-mapping).

A statement with a join, `GROUP BY`, an aggregate, `CONVERT`, `CASE`,
`DISTINCT`, `WHERE`, a second table, or a different column list keeps no
`sampleSql`, so direct replay sends the captured SQL to the mock. Direct mode
executes `sampleSql` and prints the original SQL in the report. DM mode
executes `args.sql` as-is; `--sample-sql` opts into the mapping when the target
is the CSV sample catalog rather than SQL Server.

## DirectQuery scenarios

`tools/client-simulator/power-bi/direct-query/direct-query-cases.json` models
the nine DirectQuery statements for the mock sidecar (name, lowercase `contains`
fragments, `columns`, `rows`); the mock compiles it in with `include_str!` and
answers the first matching entry. No DirectQuery statement maps to `sampleSql`,
so the captured SQL reaches the mock unchanged and `--check-data` is not used.

`tools/client-simulator/power-bi/direct-query/power-bi-directquery-catalog.json`
is the distilled metadata fixture. See
[docs/test-specs/phase-4/power-bi-directquery-trace.md](../../docs/test-specs/phase-4/power-bi-directquery-trace.md)
for the captured sequence, the selected threads, the query table, the catalog
coalescing rule, and the width deviations;
[docs/test-specs/phase-4/power-bi-import-trace.md](../../docs/test-specs/phase-4/power-bi-import-trace.md)
covers the Import capture.

## Wide entrypoints

The capture is Unicode-first: `SQLDriverConnectW`, `SQLExecDirectW`,
`SQLColAttributeW`, `SQLGetInfoW`, `SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and
catalog `...W` calls. flex-odbc exports the wide forms of those calls; direct
replay dispatches each wide call that is marked `direct` and normalizes it to
its ANSI export.

- A call in the checked-in export list that is not marked `direct` is PENDING
  ("in the checked-in flex-odbc export list but not dispatched by this replay
  backend"), including exported wide forms such as `SQLStatisticsW` and
  `SQLColumnPrivilegesW`.
- A wide call whose W form is absent from the export list but whose ANSI base
  is present is PENDING ("W entrypoint not in the checked-in flex-odbc export
  list").
- `SQLGetInfoW` is marked `direct`, normalizes to `SQLGetInfo`, and reports the
  W→ANSI thunk. `SQLGetData` is not a wide entrypoint, but the fixture
  exercises `SQL_C_WCHAR` as a C target; that target is implemented.

## Export list

`tools/client-simulator/src/direct.rs` derives its export knowledge from the
checked-in `sdk/abi-tests/exported-symbols.txt` (one symbol per line, in
export-table order; an optional second token `direct` marks a call direct
replay dispatches). The simulator derives ANSI exports (every symbol not ending
in `W`: 65 of 96) and dispatch calls (every symbol marked `direct`: 33).
PENDING reasons are reported against this checked-in list, not a runtime DLL
probe.

## Classification

- **PASS** — supported and executed; when the capture has a return code it
  matches (success and success-with-info are equivalent). A call whose
  `ENTER`/`EXIT` record was lost is still PASS but is counted as **unasserted**
  and carries a `captured return missing` note.
- **DIFF** — supported but the return code, SQLSTATE, or compared value
  differs. `--strict` turns DIFF into a process failure.
- **PENDING** — not in the checked-in export list, exported but not dispatched
  by direct replay, a Driver-Manager-owned call in direct mode (for example
  `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)`), or a function listed in the
  fixture's `knownMissingFunctions` that the Driver Manager reports as `IM001`
  because the driver does not export it. A DM-implemented call the driver also
  exports (such as `SQLGetFunctions`) is executed directly.
- **FAIL** — a call could not be dispatched (a fixture/symbolization defect),
  or an unexpected panic/error. Never expected in the checked-in fixture.

Metadata values are reported (captured vs actual) but not classified in the
first milestone: the CSV sample catalog legitimately differs from SQL Server.
`--check-data` opts into comparing `SQLGetData` values.

## DM prerequisites and limits

DM mode loads `odbc32.dll` and calls the captured wide entrypoints as-is. It
needs a driver/DSN registered in advance, for example a 64-bit DSN named
`flex-odbc-trace` pointing at the built `flex_odbc.dll` and the Rust sample.
Run:

```powershell
cargo run -p client-simulator -- replay `
    --fixture tools\client-simulator\power-bi\import\power-bi-import.json `
    --dm --dsn flex-odbc-trace --summary
```

If `SQLDriverConnectW` reports `IM002`/`IM003`/`IM004`/`IM005` (data source or
driver not found/loaded), the simulator prints a skip message and exits
successfully; registration is not automated. A real connection failure such as
`08001` is reported as a DIFF instead. CI's `e2e` job provisions the driver and
DSN with `scripts/test-dm.ps1 -Provision` and runs the replay with
`--sample-sql --strict`.

Known limits:

- The trace can lose `ENTER`/`EXIT` lines and whole allocations; the extractor
  tolerates missing calls and synthesizes missing handle allocations, but it
  cannot recover an allocation whose parent handle is also absent.
- DLL mode uses the harness's fixed symbol table, so a DLL missing an expected
  export fails at load rather than reporting that call PENDING.
- Row-value comparison is opt-in (`--check-data`) and only covers the values
  the trace prints; fixed-target values are reported as bytes/described values.
- Catalog functions replay from the DirectQuery catalog fixture; catalog calls
  that are not marked `direct` stay PENDING even when a `knownMissingFunctions`
  entry names them.

## Tests

```powershell
cargo test -p client-simulator -- --test-threads=1
.\scripts\replay-scenarios.ps1 -Parallel
```

- `src/**` unit tests cover the parser, the fixture builder, the scenario
  manifest, classification, and the report.
- `tests/trace_parse.rs` builds a fixture from a synthetic interleaved trace.
- `tests/replay_direct.rs` replays both checked-in Power BI fixtures against the
  mock sidecar and asserts no DIFF/FAIL and each scenario's known PENDING set.

The full repository gate builds the crate because it is a workspace member:
`scripts/test.ps1` runs `cargo test --workspace`.
