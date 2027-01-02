# flex-odbc test harness

A reusable conformance harness for flex-odbc sidecar implementations. It drives
the SDK (the linked library or a built `flex_odbc.dll`) through the implemented
ODBC lifecycle against any sidecar command line. The contract the server must
implement is in
[docs/developer/sidecar-guide.md](../docs/developer/sidecar-guide.md).

```text
cargo run -p flex-odbc-test-harness -- [--library | --dll <path>]
  [--sidecar <command>]... [--sidecar-env KEY=VALUE]...
  [--allow-unsupported] [--strict-acceptance]
  [--case <name>]... [--scenario <name>]...
  [--baseline-dir <dir>] [--setup-sql <file>]
  [--connection-string <string>] [--lifecycle-connection-string <string>]
  [--replay-connection-string <string>] [--queries-connection-string <string>]
  [--parameters-connection-string <string>] [--dsn-key KEY=VALUE]...
  [--user-dsn <name>]

cargo run -p flex-odbc-test-harness -- --dm --dsn <name>
  [--dm-config-failure <missing|unusable>]
  [--test-trust-dll <path> --test-trust-roots <pem>] [--baseline-dir <dir>]
```

The lifecycle body runs mock-shaped assertions only for the in-process CSV
path, the mock in library `run_commands`, or a `--sidecar` whose executable
stem is `flex-odbc-mock-sidecar` (case-insensitive, optional `.exe`). Every
other sidecar runs real-driver mode: connect and `SQLConnect` accept
`SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`, a completed connection string must be
non-empty, and the `SQLConnect` step is skipped when the configured lifecycle
string has no `DSN`.

## Options

### Connection strings

Connection strings are configurable per tier for real-driver runs:

- `--connection-string <string>` — base connection string for every tier.
- `--lifecycle-connection-string <string>`, `--replay-connection-string
  <string>`, `--queries-connection-string <string>`,
  `--parameters-connection-string <string>` — per-tier overrides; the query,
  parameter, and replay flags require their tier.
- `--dsn-key KEY=VALUE` — repeatable; adds or replaces a key in the base
  connection string (ASCII case-insensitive key, later duplicates win).
- `--user-dsn <name>` — installs a per-user DSN named `<name>` under an isolated
  `FLEX_ODBC_ODBCINI_ROOT` root, seeded from the base connection string after
  `--dsn-key`, and uses `DSN=<name>;` as the base.
- `FLEX_ODBC_HARNESS_CONNECTION_STRING` and
  `FLEX_ODBC_HARNESS_{LIFECYCLE,REPLAY,QUERIES,PARAMETERS}_CONNECTION_STRING`
  supply the same inputs; an empty value counts as unset.

Precedence per tier: tier CLI flag, tier environment variable, base CLI
`--connection-string`, base environment variable, tier default
(`DSN=mock;UID=user;PWD=secret;` for lifecycle, `DSN=replay;` for replay,
`DSN=queries;` for queries, `DSN=parameters;` for parameters). Connection-string
flags are rejected with `--dm`; environment values are ignored.

### Authentication keys

There are no `--auth` flags: authentication is expressed in the connection
string, which is passed verbatim to `SQLDriverConnect` and never logged. The
key families and required sidecar capabilities are in
[odbc-support.md](../docs/developer/odbc-support.md#data-source-authentication)
and [sidecar-guide.md](../docs/developer/sidecar-guide.md) §5. Removed
credential keys are `IM001`; the list is in sidecar-guide.md §5 and
[oauth.md](../docs/developer/oauth.md).

### Tiers and flags

With no tier flag the run is unified: one invocation runs the lifecycle (step 0)
and then every tier in order — function replay, query tier, parameter tier.

- `--library` — drive the SDK library linked into the harness.
- `--dll <path>` — load a built driver DLL. Without either flag, the harness
  loads the newest built DLL under `target`, else `--library`.
- `--sidecar <command>` — repeat for multiple implementations. If omitted, the
  harness reads newline-separated command lines from
  `FLEX_ODBC_CONFORMANCE_SIDECARS`; without a command it runs the in-process CSV
  server (one session per channel).
- `--case <name>` — repeat to run only the named query cases, in fixture order;
  every name must match exactly. Valid only for a query-bearing run.
- `--scenario <name>` — repeat to run only the named function-baseline
  scenarios, in fixture order; every name must match exactly. Valid only for a
  replay-bearing run.
- `--allow-unsupported` — skip a function-baseline scenario whose first failing
  step is a function the sidecar declared unimplemented and that returned
  `HYC00`/`IM001`. Legal only for a starter sidecar.
- `--strict-acceptance` — unified run only, with an explicit `--sidecar`: assert
  the derived acceptance counts (lifecycle, replay, query, and parameter tiers
  all pass with zero failures and skips). Rejected with a tier alias, `--case`,
  `--scenario`, `--allow-unsupported`, or `--dm`.
- `--dm` — run the Driver Manager lifecycle through `odbc32.dll` against an
  already-registered driver and DSN: environment, `SQL_ATTR_ODBC_VERSION`,
  `SQLConnectW`, query cases, diagnostics, disconnect/cleanup, disconnect, free.
  Prints `PASS`/`SKIP`/`FAIL` per step. Cannot be combined with `--library`,
  `--dll`, a tier selection, `--sidecar`, `--case`, `--scenario`,
  `--allow-unsupported`, the connection-string flags, `--dsn-key`,
  `--user-dsn`, `--setup-sql`, `--sidecar-env`, or `--strict-acceptance`.
- `--dsn <name>` — registered data source name for `--dm`; required with it.
- `--dm-config-failure <missing|unusable>` — with `--dm` and `--dsn`, observe
  the config-failure diagnostic through the Driver Manager for one shape:
  `missing` has no flex-odbc driver subkey (host `IM002`); `unusable` has one
  with a plaintext `TransportEndpoint` (host `IM001`).
- `--test-trust-dll <path>` / `--test-trust-roots <pem>` — with `--dm`, preload
  the feature-enabled test DLL and inject the server certificate PEM (ADR 0008
  decision 11). Both flags are required together.

### Driver options

- `--baseline-dir <dir>` / `FLEX_ODBC_HARNESS_BASELINE_DIR` — load
  `query-baselines.json`, `parameter-baselines.json`, and
  `function-baselines.json` from `<dir>` instead of `test-data/expected/` (query
  tier, parameter tier, function replay, and `--dm` query coverage). Empty env
  value counts as unset; the flag wins. Validation runs before any server
  starts; errors name `--baseline-dir` and the offending path.
- `--setup-sql <file>` — optional data-seeding statements executed once per
  driver/server iteration after the lifecycle and replay tiers and before the
  query tier (or the parameter tier when the query tier is not selected).
  Rejected unless the run is query- or parameter-bearing, and rejected with
  `--dm`. The file must exist, be readable, and contain at least one statement;
  missing, unreadable, empty, and comment-only files are usage errors naming
  `--setup-sql`. Success prints `SUMMARY tier=setup passed=<n> failed=0`; a
  failure prints `FAIL  setup ...` with diagnostics and `SUMMARY tier=setup
  passed=<n> failed=1`.
- `--sidecar-env KEY=VALUE` — repeatable; adds an environment variable to every
  child process spawned from `--sidecar`, overriding inherited values (the rest
  of the environment, including `FLEX_ODBC_SAMPLE_DATA`, still reaches the
  child). Rejected with `--dm`, and rejected without an explicit `--sidecar`
  (including the in-process CSV path and `FLEX_ODBC_CONFORMANCE_SIDECARS`).
  Values are never printed.

The single-tier selectors are the deprecated aliases `--replay`, `--queries`,
and `--parameters`: hidden from `--help` but still accepted, each selects its
own tier, and they may combine. The tiers are function replay (see Replay), the
query tier (`query-baselines.json`), and the parameter tier
(`parameter-baselines.json`).

Each tier that runs prints exactly one stable line for scripts and CI, in
addition to the human `PASS`/`FAIL`/`PEND` output:

```text
SUMMARY tier=lifecycle passed=<n> failed=<n>
SUMMARY tier=replay passed=<n> failed=<n> pending=<n> skipped=<n>
SUMMARY tier=setup passed=<n> failed=<n>
SUMMARY tier=queries passed=<n> failed=<n>
SUMMARY tier=parameters passed=<n> failed=<n>
```

`skipped` is `0` when no skip is in effect.

The harness resolves its fixture directory at runtime, in this order:

1. `FLEX_ODBC_TEST_DATA` when set and non-empty, used unconditionally (no
   existence check and no fallback; an empty value is treated as unset);
2. `test-data/` beside the running executable, when it is a directory;
3. `test-data/` one level above the running executable, when it is a directory;
4. `test-data/` next to the crate manifest directory (the in-repo fallback).

The resolved directory supplies the baselines and source CSVs; the harness sets
`FLEX_ODBC_SAMPLE_DATA` to it for every sidecar it spawns and for the in-process
CSV server.

The command is a full gRPC server command line, so quoted paths and runtimes
work:

```powershell
cargo run -p flex-odbc-test-harness -- --dll target\release\flex_odbc.dll `
  --sidecar "dotnet samples\csharp-sample\src\bin\Debug\net10.0\CSharpSidecar.dll" `
  --sidecar "java -jar samples\java-sample\target\java-sidecar.jar"
```

For each command the harness allocates an environment and two connections and
checks the lifecycle SQLSTATEs, truncation, non-ASCII handling, `SQLConnect`,
free-with-live-children, and sidecar exit on environment free.

## Package layout

`src/` is the reusable harness (`DriverApi`/`SidecarConfig`, the CLI, the mock
sidecar); `tests/` is the SDK conformance suite against the mock. Baseline
loaders and replay runners are split the same way in both suites.

## Library use

`run_commands(&DriverMode::Dll(path), &[sidecar])` runs the lifecycle;
`SidecarConfig` and the lifecycle helpers are public for repository tests.

## Result fixtures

`test-data/customers.csv` and `test-data/orders.csv` are the source data the
CSV-backed samples load from `FLEX_ODBC_SAMPLE_DATA`. The SQL Server capture is
the oracle; the JSON schema and capture workflow are in
[tools/sqlserver-baseline/README.md](../tools/sqlserver-baseline/README.md#output-schema).

`test-data/expected/parameter-baselines.json` is a separate, hand-authored,
schema-version-1 fixture for `--parameters`; it is not a SQL Server capture.
Each case has `name`, `sql`, `ordered`, `parameters`, `columns`, and `rows`; a
parameter has `number` (1-based), `valueType` (the ODBC C type, e.g.
`SQL_C_CHAR` 1), `parameterType` (the ODBC SQL type, e.g. `SQL_INTEGER` 4),
`columnSize`, `decimalDigits`, and a typed `value` such as `{ "text": "3" }`.
The runner encodes `text` in the active code page (UTF-16LE for `SQL_C_WCHAR`)
plus a NUL, sets the indicator to the byte length without the NUL, and includes
the NUL in `BufferLength`.

The test layers read the JSON; the mock sidecar hard-codes rows mirroring these
cases, and `test-harness/tests/query_baseline_replay.rs` fails if the two drift.

### Expected cases

`query_cases()` returns ten cases; names come from each file's `# name:` line.
The case list and coverage are in
[query-fixture-cases.md](../docs/test-specs/phase-0/query-fixture-cases.md#scenarios).

## SQL Server baselines

The expected JSON and CSV views are generated from SQL Server through its ODBC
driver; `tools/sqlserver-baseline` owns the capture commands, scenario catalog,
and output schema (see
[tools/sqlserver-baseline/README.md](../tools/sqlserver-baseline/README.md)).
Never hand-edit the generated JSON.

## Replay

`test-harness/src/function_baseline_replay/` turns captured scenarios back into
the same calls against the driver and asserts them with the baseline matcher:

- **Policy:** only `replay == "flex" && portability == "portable"` scenarios
  run; `dm` captures are reference-only and `capture-only` scenarios assert
  server behavior. The policy and tester workflow are in
  [docs/test-specs/README.md](../docs/test-specs/README.md) and
  [.claude/skills/odbc-test-author/SKILL.md](../.claude/skills/odbc-test-author/SKILL.md).
- **Pending:** a flex/portable scenario that cannot replay yet is pending with a
  reason: an explicit `PENDING_REPLAY` entry or an automatic pending on an
  unmapped call. Enforcement is in
  [SKILL.md](../.claude/skills/odbc-test-author/SKILL.md#classifying-scenarios-for-replay).
- The harness CLI runs the replay tier with `--replay`; the SDK conformance
  suite runs it against the mock in
  `test-harness/tests/function_baseline_replay.rs`.

```powershell
cargo run -p flex-odbc-test-harness -- --library --queries --case customer_types `
  --case longvarchar_20kb --sidecar "target\debug\rust-sidecar.exe"
```

When a function is implemented, its scenarios move out of `PENDING_REPLAY` into
the replayed set in the same commit. `--replay`, `--queries`, and `--parameters`
together are the golden suite; only the Java sample runs the function-replay
wave (`--strict-acceptance`), while the Rust and C# starters (ADR 0015) run the
lifecycle plus `--queries --case customer_types --case longvarchar_20kb`.

### Comparison

`--queries` runs each `query_cases()` SQL, fetches every row, reads each column
with `SQLGetData`, and compares the text rows with `query-baselines.json`.
`--parameters` does the same with `SQLBindParameter(SQL_PARAM_INPUT)` and
`DSN=parameters;`. Numbers compare numerically (`400` == `400.00`, `0.050` ==
`0.05`), booleans as `true`/`1` and `false`/`0`, and everything else as exact
text (timestamps are exact text, `YYYY-MM-DD HH:MM:SS.fff`). Rows are ordered by
default with unordered matching available. The expected rows come from the
capture, not from recomputing the join in test code.
