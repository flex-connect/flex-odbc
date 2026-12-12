# client-simulator

Replay a captured ODBC application trace against flex-odbc without writing a
new test program for each application.

The simulator has two halves:

- `extract` parses a Windows Driver Manager (`odbc32.dll`) `SQL.LOG` trace,
  keeps a compact per-connection call sequence, and writes a credential-free
  JSON fixture.
- `replay` drives flex-odbc with the captured calls, directly (linked library
  or built DLL) or through the Driver Manager, and reports PASS / DIFF /
  PENDING / FAIL per call.

Scenarios are named fixtures in `test-data/power-bi/scenarios.json`. The
registry holds Power BI Desktop's Import-mode load of `customers` and `orders`
(`power-bi-import`) and its DirectQuery analytics workload
(`power-bi-direct-query`, nine parameterized aggregate statements). The tool
is generic: each scenario replays in its own process, so scenarios can run in
parallel without sharing the process-global sidecar configuration.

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
       --out test-data\power-bi\import\power-bi-import.json
   ```

The extractor selects the **last two sessions that execute a table SELECT**
unless `--thread <id>` is given; `--sessions last-table-selects` names that
heuristic. For the checked-in Power BI Import capture those are
`7250-48a4` (orders) and `18f4-66cc` (customers); the session name comes from
the table in the executed statement. For the DirectQuery capture they are
`7980-398c` and `25e0-7db0`; no statement matches the simple import shape, so
the session name stays the thread id.

## Scenarios

`test-data/power-bi/scenarios.json` is the scenario registry:

```json
{
  "schemaVersion": 1,
  "scenarios": [
    { "name": "power-bi-import", "fixture": "import/power-bi-import.json" },
    { "name": "power-bi-direct-query",
      "fixture": "direct-query/power-bi-directquery.json" }
  ]
}
```

Fixture paths resolve relative to the manifest. Names are non-empty and unique,
and every fixture must exist; `client-simulator scenarios` lists the validated
entries and exits non-zero on an invalid manifest.

`scripts/replay-scenarios.ps1` builds the simulator and mock once, then runs
`client-simulator.exe replay --scenario <name>` once per scenario — one OS
process per scenario. `-Parallel` starts them together, `-Scenario <name>`
restricts the run to one entry, `-Manifest <path>` selects another registry, and
every run writes `target\client-simulator\<name>.log`. The script exits
non-zero if any replay fails.

## CLI

```text
client-simulator extract --trace <SQL.LOG> [--thread <id>]... \
    [--sessions last-table-selects] [--application <name>] [--mode <name>] --out <fixture.json>

client-simulator replay --scenario <name> [--manifest <path>] \
    (--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
    [--summary] [--strict] [--check-data]

client-simulator replay --fixture <fixture.json> \
    (--direct --library | --direct --dll <dll>) [--sidecar <cmd>]... \
    [--summary] [--strict] [--check-data]

client-simulator replay --fixture <fixture.json> --dm --dsn <name> \
    [--summary] [--strict] [--sample-sql]

client-simulator scenarios [--manifest <path>]
```

Direct mode is hermetic. With `--scenario`, `--sidecar` defaults to the mock
`target\debug\flex-odbc-mock-sidecar.exe`; with `--fixture` it defaults to
`target\debug\rust-sidecar.exe`. Pass any sidecar command line, including the
mock, the C# sidecar (`dotnet ...`), or the Java sidecar (`java -jar ...`).
`--sidecar` may be repeated; the replay runs once per command and fails if any
run does. `--fixture` and `--scenario` are mutually exclusive.

- `--summary` prints only the counts and grouped pending functions.
- `--strict` makes a DIFF fail the process (PENDING never fails).
- `--sample-sql` makes DM mode use the fixture's sample-catalog mapping where
  one exists. The CSV sample catalog does not accept the captured SQL Server
  text, so the CI e2e job passes this flag; without it DM mode sends the
  captured SQL unchanged.
- `--check-data` compares `SQLGetData` indicator/text with the capture. The
  first milestone does not require it; call/support status is the primary
  result.

## Fixture schema

```json
{
  "schemaVersion": 1,
  "capturedWith": {
    "tool": "client-simulator/1",
    "application": "Power BI Desktop",
    "mode": "import",
    "driver": "SQLSRV32.DLL",
    "driverVersion": "10.00.26100",
    "dbms": "Microsoft SQL Server 16.00.4245"
  },
  "knownMissingFunctions": ["SQLMoreResults", "SQLTablesW"],
  "sessions": [
    {
      "name": "orders",
      "process": "Microsoft.Mashu",
      "thread": "7250-48a4",
      "steps": [
        { "id": "001-alloc_env", "call": "SQLAllocHandle",
          "args": { "handle": "env", "handleType": 1,
                    "handleTypeName": "SQL_HANDLE_ENV" },
          "expect": { "returnCode": 0, "returnName": "SQL_SUCCESS" } },
        { "id": "014-exec_direct", "call": "SQLExecDirectW",
          "args": { "handle": "stmt",
                    "sql": "select \"order_id\", ... from \"flex_odbc_test\".\"dbo\".\"orders\"",
                    "sampleSql": "select order_id, ... from orders order by order_id" },
          "expect": { "returnCode": 0, "returnName": "SQL_SUCCESS" } },
        { "id": "015-bind_parameter_1", "call": "SQLBindParameter",
          "args": { "handle": "stmt", "parameter": 1,
                    "inputOutputType": 1, "inputOutputTypeName": "SQL_PARAM_INPUT",
                    "valueType": -16, "valueTypeName": "SQL_C_SLONG",
                    "parameterType": 4, "parameterTypeName": "SQL_INTEGER",
                    "columnSize": 10, "decimalDigits": 0, "bufferLength": 8,
                    "value": { "integer": 0 } },
          "expect": { "returnCode": 0, "returnName": "SQL_SUCCESS" } }
      ]
    }
  ]
}
```

Properties:

- Handles are symbolic (`env`, `dbc`, `stmt`, or numbered variants). Raw
  addresses are never stored; `Fixture::validate` rejects them.
- The connection string is always `******`; the extractor never writes a
  credential even if a future trace is not masked.
- `knownMissingFunctions` lists functions the extractor observed anywhere in
  the raw trace that direct replay could not dispatch at extraction time
  (catalog probes happen on Power BI threads outside the data sessions, so they
  are documented here rather than as steps). The extractor shares its capability
  source with replay dispatch, so adding a `direct` marker stops new
  extractions from recording that function. The checked-in Import fixture
  predates the `SQLMoreResults` marker and keeps its recorded set.
- A step with no `returnCode` is one whose `ENTER` or `EXIT` line the trace
  lost. The replay still executes it and reports PASS if it succeeds.
- `synthesized: true` marks an allocation the trace lost entirely (the
  customers session is missing its DBC allocation); the extractor inferred it
  from the handles later calls use and inserted a `SQLAllocHandle` step so the
  session can run.
- `dmOnly: true` marks a call the trace saw the Driver Manager handle. Direct
  replay keeps `SQLSetEnvAttr(SQL_ATTR_CONNECTION_POOLING)` PENDING because the
  pooling state never reaches the driver. `SQLGetFunctions` is also
  DM-implemented, but the driver exports it, so direct replay executes the
  captured call once the direct backend supports it; DM mode executes both as
  captured.

## Parameter bindings

The extractor turns every captured `SQLBindParameter` into a step. The DM trace
prints the value pointer (`PTR 0x...`), not the bytes it points to, so the
fixture carries a **synthesized** typed value rather than a capture oracle:

| C value type (`valueType`) | Synthesized `value` | Indicator |
| --- | --- | --- |
| `SQL_C_SLONG` (-16) | `{"integer": 0}` | 4 bytes |
| `SQL_C_DOUBLE` (8) | `{"double": 0.0}` | 8 bytes |
| `SQL_C_TYPE_TIMESTAMP` (93) | `{"timestamp": "2023-01-01T00:00:00"}` | 16 bytes |

These are the C types the captured DirectQuery binds use with
`SQL_PARAM_INPUT`. Any other C type fails extraction with a message naming the
function and the type; the extractor never guesses a value shape. The step
records `parameter`, `inputOutputType`(+Name), `valueType`(+Name),
`parameterType`(+Name), `columnSize`, `decimalDigits`, `bufferLength`, and the
typed `value`. `Fixture::validate` requires those fields, a 1-based parameter
number, and a value variant that matches `valueType`.

Direct replay builds the retained bind buffer from the value and dispatches
through the harness's `bind_parameter_value`; `SQLBindParameter` and
`SQLMoreResults` are both marked `direct`. The fixed C values ignore
`BufferLength` at the driver boundary, matching the ODBC C ABI.

## SQL mapping

Power BI sends quoted, three-part SQL
(`select "order_id", ... from "flex_odbc_test"."dbo"."orders"`). The sample
catalogs intentionally do not accept it. The fixture keeps the captured text in
`args.sql` (the trace's CRLF escapes normalized to spaces, with the NTS NUL
removed) and adds `args.sampleSql` **only** for the exact simple import shape:
one `SELECT` (optionally `TOP n`) of the table's complete column list from one
three-part `"<catalog>"."dbo"."<table>"` name. The two mapped queries are:

- orders → `select order_id, customer_id, revenue, order_ts, discount_rate,
  quantity, paid from orders order by order_id`
- customers → `select customer_id, name, country, created_at, credit_limit,
  active, rating from customers order by customer_id`

A statement with a join, `GROUP BY`, an aggregate, `CONVERT`, `CASE`,
`DISTINCT`, `WHERE`, a second table, or a different column list keeps no
`sampleSql`, so direct replay sends the captured SQL to the mock. This is what
lets analytics captures replay without a SQL Server connection.

Direct mode executes `sampleSql` and prints the original SQL in the report. DM
mode executes `args.sql` as-is, because the point of the DM tier is to exercise
the real driver path; `--sample-sql` opts into the mapping when the target is
the CSV sample catalog rather than SQL Server.

## DirectQuery scenario

`test-data/power-bi/direct-query/direct-query-cases.json` models the nine
DirectQuery statements for the mock sidecar. Each entry has a `name`, a list of
lowercase `contains` fragments, reference-style `columns`
(`name`, `typeCode`, `columnSize`, `decimalDigits`, `nullable`), and `rows` of
cell text. The mock compiles the file in with `include_str!`, normalizes the
received SQL (lowercase, whitespace collapsed, parameters substituted), and
answers with the first entry whose fragments all appear; entries are ordered
most-specific first. Characters the trace prints (`SQLGetData` text such as the
country revenue sums) are mirrored; fixed numeric values are not printed by the
DM trace and use the values the sample CSVs produce for the same aggregates.
No DirectQuery statement maps to `sampleSql`, so the captured SQL reaches the
mock unchanged and `--check-data` is not used for this scenario.

See `docs/test-specs/phase-4/power-bi-directquery-trace.md` for the captured
sequence, the two selected threads, and the query table.

## Wide entrypoints

The capture is Unicode-first: `SQLDriverConnectW`, `SQLExecDirectW`,
`SQLColAttributeW`, `SQLGetInfoW`, `SQLSetConnectAttrW`, `SQLSetStmtAttrW`, and
catalog `...W` calls. flex-odbc exports the wide forms of those calls; direct
replay dispatches only the four it normalizes to ANSI.

- Direct replay normalizes a wide call to its ANSI export when the call is
  marked `direct` in the export list and records the thunk in the report.
- A call in the checked-in export list that is not marked `direct` is PENDING
  with the reason "in the checked-in flex-odbc export list but not dispatched
  by this replay backend", including exported wide forms such as
  `SQLSetConnectAttrW` and `SQLTablesW`.
- A wide call whose W form is absent from the export list but whose ANSI base
  is present is PENDING with the reason "W entrypoint not in the checked-in
  flex-odbc export list".
- `SQLGetInfoW` is marked `direct`, normalizes to `SQLGetInfo`, and reports the
  W→ANSI thunk.
- `SQLGetData` is not a wide entrypoint, but the fixture exercises
  `SQL_C_WCHAR` as a C target; that target is implemented.

## Export list

`tools/client-simulator/src/direct.rs` derives its export knowledge from the
checked-in `sdk/abi-tests/exported-symbols.txt`, which the ABI export test and
`scripts/test.ps1` also read. One symbol per line, in export-table order; an
optional second token `direct` marks a call direct replay dispatches. Blank lines and `#` comment lines are ignored. The
simulator derives:

- ANSI exports — every symbol not ending in `W` (61 of 91).
- Dispatch calls — every symbol marked `direct` (18).

PENDING reasons are reported against this checked-in list, not a runtime DLL
probe.

## Classification

- **PASS** — supported and executed; when the capture has a return code it
  matches (success and success-with-info are equivalent). A call whose
  `ENTER`/`EXIT` record was lost is still PASS but is counted as **unasserted**
  and carries a `captured return missing` note; the summary reports the
  subtotal.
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
first milestone: the CSV sample catalog legitimately differs from SQL Server
(column sizes, type names, and display sizes). `--check-data` opts into
comparing `SQLGetData` values.

## DM prerequisites and limits

DM mode loads `odbc32.dll` and calls the captured wide entrypoints as-is. It
needs a driver/DSN registered in advance, for example a 64-bit DSN named
`flex-odbc-trace` pointing at the built `flex_odbc.dll` and the Rust sample.
Run:

```powershell
cargo run -p client-simulator -- replay `
    --fixture test-data\power-bi\import\power-bi-import.json `
    --dm --dsn flex-odbc-trace --summary
```

If `SQLDriverConnectW` reports `IM002`/`IM003`/`IM004`/`IM005` (data source or
driver not found/loaded), the simulator prints a skip message and exits
successfully; registration is not automated. A real connection failure such as
`08001` is reported as a DIFF instead. CI's `e2e` job provisions the driver and
DSN with `scripts/test-dm.ps1 -Provision` and runs the replay with
`--sample-sql --strict`, so a DIFF fails the job and PENDING calls are the
remaining unimplemented surface.

Known limits:

- The raw `SQL.LOG` is not checked in and the capture recipe is manual.
- The trace can lose `ENTER`/`EXIT` lines and whole allocations; the extractor
  tolerates missing calls and synthesizes missing handle allocations, but it
  cannot recover an allocation whose parent handle is also absent. An `EXIT`
  whose `ENTER` was lost becomes a call with the captured return (and the
  `EXIT` arguments); an `ENTER` whose `EXIT` was lost becomes a call with no
  captured return. Metadata probes are idempotent, so a reconstructed sequence
  can contain more calls than the application visibly issued.
- The checked-in Import fixture reconstructs 228 calls; 53 supported calls have
  no captured return because the interleaved trace lost their `ENTER`/`EXIT`
  record (for example 12 of 45 `SQLColAttributeW` per connection, 11/8
  `SQLGetData`, 2/1 `SQLFetch`, 2 `SQLGetInfoW`, and the orders connect). They
  execute but are not asserted, and the summary prints
  `PASS 222 (53 unasserted: captured EXIT lost)  DIFF 0  PENDING 6  FAIL 0`.
- DLL mode uses the harness's fixed symbol table, so a DLL missing an expected
  export fails at load rather than reporting that call PENDING. All 51 symbols
  the harness's `DllDriver` resolves are present.
- Row-value comparison is opt-in (`--check-data`) and only covers the values
  the trace prints; fixed-target values are reported as bytes/described values.
- Catalog functions are not replayed (no fixture includes them as steps); they
  are reported PENDING and listed in `knownMissingFunctions`.
- The DirectQuery fixture models its result sets in the mock; the raw trace's
  catalog/preview threads are not extracted, and bound parameter values are
  synthesized because the trace prints the value pointer, not the bytes.

## Tests

```powershell
cargo test -p client-simulator -- --test-threads=1
.\scripts\replay-scenarios.ps1 -Parallel
```

- `src/**` unit tests cover the parser (interleaving, escapes, wrapped lines,
  missing `ENTER`/`EXIT`, diagnostics), the fixture builder (symbolic handles,
  redaction, sample mapping, bind extraction, synthesis, selection), the
  scenario manifest, classification, and the report.
- `tests/trace_parse.rs` builds a fixture from a synthetic interleaved trace.
- `tests/replay_direct.rs` replays both checked-in Power BI fixtures against the
  mock sidecar and asserts no DIFF/FAIL and each scenario's known PENDING set.
- `scripts/replay-scenarios.ps1` replays every manifest entry in its own
  process, serially or with `-Parallel`.

The full repository gate builds the crate because it is a workspace member:
`scripts/test.ps1` runs `cargo test --workspace`.
