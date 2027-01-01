# Harness driver options (Phase 0)

This spec covers task `harness-driver-options`: a driver-specific baseline
directory override (`--baseline-dir` / `FLEX_ODBC_HARNESS_BASELINE_DIR`),
optional data seeding before the query or parameter tier (`--setup-sql`), and
per-sidecar environment variables (`--sidecar-env`). It is harness tooling,
not an ODBC entrypoint. There is no SQL Server capture, no `ScenarioDefinition`,
no `REQUIRED_SCENARIOS` change, and no baseline edit. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes.

## Normative sources

- The task's settled contract: the architect owns the baseline override,
  data-seeding, and sidecar-environment decisions reproduced below.
- `docs/test-specs/phase-0/harness-one-run.md`,
  `docs/test-specs/phase-0/harness-unsupported.md`, and
  `docs/test-specs/phase-0/harness-real-driver-connection.md`: the existing
  CLI, tier, `--case`/`--scenario`, `SUMMARY`, and connection-string
  semantics this task extends.
- `test-harness/README.md`: the current harness contract.
- Existing baseline loaders: `query_baselines::load_query_cases`,
  `parameter_baselines::load`/`validate`/`parameter_cases`,
  `function_baselines::load`, and `query_baselines::data_dir()`.
- `crates/flex-odbc-test-support/src/grpc_fixture.rs`: `GrpcCommandServer` and
  `spawn_child`; `test-harness/src/bin/mock_sidecar/` for the report file and
  modeled DML/query fixtures.
- No Microsoft ODBC reference page applies: this task changes no ODBC
  entrypoint, return code, or SQLSTATE. The Reference digest is therefore not
  applicable (the reference decides ODBC behavior; this is CLI/harness
  behavior). The host-owned SQLSTATEs named in tests (`08001` empty connection
  string) are existing, unchanged behavior from the ODBC behavior rule.

## Driver-specific baseline override

### Flag and environment

| Flag / variable | Meaning |
| --- | --- |
| `--baseline-dir <dir>` | Directory supplying the harness baseline JSON files. |
| `FLEX_ODBC_HARNESS_BASELINE_DIR` | Same directory; an empty value counts as unset. The CLI flag wins over the environment variable. |

The directory holds files with the same names as `test-data/expected/`:

- `query-baselines.json`
- `parameter-baselines.json`
- `function-baselines.json`

`sql-normalization.json` is not loaded by the harness CLI (the mock sidecar's
own unit test reads the checked-in file directly), so it is not applicable.

### Routing

Every harness baseline load routes through the override:

- the query tier (`load_query_cases`),
- the parameter tier (`parameter_cases_from`: load plus validation),
- the function replay (`function_baselines::load`),
- and the `--dm` query coverage.

Sample data (`customers.csv`, `orders.csv`, `FLEX_ODBC_SAMPLE_DATA`) is NOT
overridden; it stays the resolved `data_dir()`.

### Validation

All validation runs before any server starts (no sidecar is spawned and the
in-process server is not started):

- The directory must exist and be a directory.
- Each baseline file required by the selected tiers must exist, be readable,
  and parse/validate with the existing loader (query: `load_query_cases`;
  parameter: load plus validate; function: `function_baselines::load`).
- Files for unselected tiers are not required to exist (a partial override
  directory works for a subset run).
- Errors name `--baseline-dir` and the offending path.

`--case`/`--scenario` selection applies to the overridden documents exactly as
before (exact case-sensitive names, fixture order; unmatched names fail before
any server starts). `--strict-acceptance` derives its counts from the
overridden documents.

The harness never writes to the override directory or to
`test-data/expected/`; there is no capture/record mode.

## Optional data seeding

### Flag

| Flag | Meaning |
| --- | --- |
| `--setup-sql <file>` | Optional data-seeding statements, executed after the lifecycle and replay tiers and before the query or parameter tier. A single value; the last occurrence wins if repeated (like `--connection-string`). |

Validation runs before any server starts:

- Requires a query-bearing or parameter-bearing run (unified, `--queries`, or
  `--parameters`). Rejected with `--replay` alone: the error names `--setup-sql`
  and states it requires a query- or parameter-bearing run.
- Rejected with `--dm`: the error names `--setup-sql` and `--dm`.
- The file must exist and be readable.
- A file with no statements (empty, whitespace, or comments only) is a usage
  error naming `--setup-sql`.

### Statement splitting

`setup_sql::split_setup_sql(text) -> Vec<String>` splits on `;` outside:

- single-quoted string literals (`'...'`, with `''` escaping a quote),
- double-quoted identifiers (`"..."`, with `""` escaping a quote),
- line comments (`--` to end of line),
- block comments (`/* ... */`).

`[` and `]` are ordinary text (ADR 0043): a `;` inside `[...]` splits.
Each statement is the trimmed text between separators with its terminating `;`
removed; comments inside a statement are kept verbatim. Segments that are
empty or contain only whitespace/comments are skipped. A final statement
without a trailing `;` is included. An unterminated string, quoted identifier,
or block comment swallows the rest of the text into the current statement (no
error). SQL stays ANSI/ODBC; the harness does not rewrite it. `setup_sql::load_setup_sql(path)` reads the file and applies the same
split; an empty/comment-only file is a usage error naming `--setup-sql`.

### Execution

Runs once per driver/server iteration (once in `run_cli`, once per `--sidecar`
command in `run_cli_sidecars`), after the lifecycle (step 0) and after the
replay tier, immediately before the query tier (or before the parameter tier
when the query tier is not selected). It uses the resolved queries connection
string (`selection.connections.queries`, including
`--queries-connection-string`, base, environment, and `--user-dsn`):

- allocate ENV,
- set `SQL_ATTR_ODBC_VERSION` to `SQL_OV_ODBC3`,
- allocate DBC,
- `SQLDriverConnect` (accept `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`),
- for each statement allocate/use a statement, `SQLExecDirect` ANSI with
  `SQL_NTS`, accept `SQL_SUCCESS`, `SQL_SUCCESS_WITH_INFO`, or `SQL_NO_DATA`
  (zero-row searched DML), close the cursor (`SQLFreeStmt(SQL_CLOSE)`) and
  free the statement,
- disconnect and free handles at the end (success or failure).

### Output

- Success: print `SUMMARY tier=setup passed=<n> failed=0` (n = statements
  executed).
- Statement failure: print `FAIL  setup statement <1-based index>` followed by
  an indented line with the driver diagnostics (SQLSTATE and message; optionally
  the statement text truncated to 200 characters), then
  `SUMMARY tier=setup passed=<n> failed=1`, skip the query/parameter tiers, and
  exit non-zero.
- Connect failure: print `FAIL  setup connect` with the DBC diagnostics and
  `SUMMARY tier=setup passed=0 failed=1`.
- When `--setup-sql` is absent there is no setup connection and no
  `SUMMARY tier=setup` line (mock/CSV defaults unchanged).

## Sidecar environment

### Flag

| Flag | Meaning |
| --- | --- |
| `--sidecar-env KEY=VALUE` | Repeatable. Adds an environment variable to every child process spawned from `--sidecar`. |

Split at the first `=`: key before, value after (the value may be empty or
contain `=`). A pair without `=` or with an empty key is a usage error naming
`--sidecar-env` and the `KEY=VALUE` form; the error never echoes the value or
the whole malformed argument.

Duplicates are applied in argument order; a later duplicate key wins; key
matching is ASCII case-insensitive (Windows environment semantics); the last
spelling is passed.

Validation runs before any server starts:

- Rejected with `--dm`: the error names `--sidecar-env` and `--dm`.
- Rejected when no explicit `--sidecar` flag is present: the error names
  `--sidecar-env` and `--sidecar`. This includes the in-process CSV path and
  commands supplied only through `FLEX_ODBC_CONFORMANCE_SIDECARS`.

### Passing and secrecy

Every sidecar process started from `--sidecar` receives the pairs as
environment variables, overriding inherited values of the same name, in
addition to the inherited environment (including `FLEX_ODBC_SAMPLE_DATA`). The
harness's own process environment is not modified.

`--sidecar-env` values are never printed or logged in errors, usage, `--help`,
or run output; errors name the key only.

## Public API for tests

The harness crate root exposes or re-exports:

```rust
pub const BASELINE_DIR_ENV: &str = "FLEX_ODBC_HARNESS_BASELINE_DIR";

pub struct BaselinePaths {
    pub query: PathBuf,
    pub parameter: PathBuf,
    pub function: PathBuf,
}
impl BaselinePaths {
    pub fn resolve(override_dir: Option<&Path>) -> Self;
}

pub fn baseline_dir_from_env() -> Option<PathBuf>;
pub fn validate_baseline_dir(dir: &Path) -> Result<(), String>;
pub fn parse_sidecar_env(text: &str) -> Result<(String, String), String>;

pub mod setup_sql {
    pub fn split_setup_sql(text: &str) -> Vec<String>;
    pub fn load_setup_sql(path: &Path) -> Result<Vec<String>, String>;
}

// flex_odbc_test_harness::parameter_baselines
pub fn parameter_cases_from(path: &Path) -> Result<Vec<ParameterCase>, String>;

// flex_odbc_test_support::GrpcCommandServer
impl GrpcCommandServer {
    pub fn start(command: &str) -> Result<Self, String>; // unchanged
    pub fn start_with_env(
        command: &str,
        env: &[(String, String)],
    ) -> Result<Self, String>;
}

pub struct RunSelection<'a> {
    // existing fields...
    pub baselines: &'a BaselinePaths,
    pub setup_sql: Option<&'a [String]>,
    pub sidecar_env: &'a [(String, String)],
}
```

`GrpcCommandServer::start` keeps its signature and behavior for existing
callers; `spawn_child` applies `.env(key, value)` per pair, and the parent
process environment is untouched.

## Acceptance matrix

All cases are in `test-harness/tests/harness_driver_options.rs` and are fast
(no full replay). CLI cases spawn the binary through
`env!("CARGO_BIN_EXE_flex-odbc-test-harness")` and clear ambient
`FLEX_ODBC_CONFORMANCE_SIDECARS`, `FLEX_ODBC_HARNESS_*`, `MOCK_SIDECAR_*`, and
`FLEX_ODBC_ODBCINI_ROOT` variables before applying their own. Environment
mutations use `EnvGuard`; the suite runs under `--test-threads=1`.

| Test id | Assertion |
| --- | --- |
| `parse_sidecar_env_requires_key_value_form_without_echoing_values` | `parse_sidecar_env` accepts `KEY=VALUE` including an empty value and a value containing `=`; rejects a pair without `=` and an empty key with an error naming `--sidecar-env` and `KEY=VALUE` that never contains the value. |
| `split_setup_sql_splits_on_top_level_semicolons` | `split_setup_sql` splits only on top-level `;`: single-quoted literals (including `''` escape), double-quoted identifiers (including `""` escape), `--` line comments, and `/* */` block comments do not split; `[` and `]` are ordinary text, so a `;` inside `[...]` splits; comments inside a statement are preserved verbatim; empty, whitespace-only, and comment-only segments are skipped; a trailing statement without `;` is included; unterminated string, quoted identifier, or block comment swallows the rest; `load_setup_sql` splits a file and rejects empty/comment-only files naming `--setup-sql`. |
| `baseline_paths_resolve_override_or_checked_in_defaults` | `BaselinePaths::resolve(None)` yields `data_dir()/expected/{query,parameter,function}-baselines.json`; `resolve(Some(dir))` yields `<dir>/...`; `baseline_dir_from_env` treats empty as unset; `validate_baseline_dir` accepts a directory and rejects a missing path and a file naming `--baseline-dir` and the path; `parameter_cases_from` loads the checked-in parameter cases and rejects a missing path. |
| `cli_baseline_dir_validation_precedes_server_start` | Nonexistent dir, file-instead-of-dir, missing required file, and malformed JSON: non-zero exit, stderr names `--baseline-dir` and the offending path; a nonexistent `--sidecar` is not started (no `could not start`); an invalid environment-only dir names `--baseline-dir` and the path; a partial override dir with only `query-baselines.json` works for `--queries` with sample data still from `data_dir()`; the CLI flag wins over the environment variable. |
| `cli_baseline_dir_overrides_query_parameter_and_function_baselines` | A custom query baseline (modeled mock query, custom case name) passes with `--queries --case <name>` and a modified expected row fails; a copied query baseline passes in-process and fails after changing an expected value; a copied `parameter-baselines.json` passes `--parameters` and fails after changing an expected row; a filtered `function-baselines.json` with only `connect_reconnect` replays green and a modified expectation fails; `--case`/`--scenario` names absent from the override fail before any server starts; `--strict-acceptance` derives counts from the full override directory and passes; override and checked-in files are unmodified. |
| `cli_setup_sql_validation_precedes_server_start` | `--setup-sql` with `--replay` only is rejected naming `--setup-sql` and the requirement (query-bearing/parameter-bearing); with `--dm` names `--setup-sql` and `--dm`; a missing file names `--setup-sql` and the path; empty and comment-only files name `--setup-sql`; no server starts. |
| `cli_setup_sql_executes_statements_before_query_tier` | With the mock sidecar and `MOCK_SIDECAR_REPORT`, a setup file of modeled ANSI DDL+DML plus `--queries --case customer_types`: exit 0, `SUMMARY tier=setup passed=2 failed=0`, the setup `request exec_direct` lines precede the query-tier execute in the report, the query tier passes, and both the setup and query connections use the configured `--queries-connection-string` (redacted in the report; no secret echoed). A `--parameters`-only run also prints `SUMMARY tier=setup passed=2 failed=0` before the parameter tier. |
| `cli_setup_sql_failure_reports_diagnostics_and_exits_nonzero` | A valid statement followed by the mock `FAIL` trigger: non-zero exit, output names statement index 2 and includes the SQLSTATE (`HY000`) and message, `SUMMARY tier=setup passed=1 failed=1`, and no `SUMMARY tier=queries` line. An empty queries connection string gives `FAIL  setup connect`, the DBC SQLSTATE `08001`, `SUMMARY tier=setup passed=0 failed=1`, and no query tier. |
| `cli_setup_sql_absent_is_a_noop` | A run without `--setup-sql` prints no `SUMMARY tier=setup` line, executes only the query tier's `exec_direct`, and behaves as before. |
| `cli_sidecar_env_validation_precedes_server_start` | Malformed pair (missing `=`, empty key) names `--sidecar-env` and `KEY=VALUE` without echoing the value and before starting a nonexistent sidecar; with `--dm` names `--sidecar-env` and `--dm`; without explicit `--sidecar` (in-process path and with `FLEX_ODBC_CONFORMANCE_SIDECARS` set) names `--sidecar-env` and `--sidecar` with no tier output. |
| `cli_sidecar_env_reaches_every_sidecar_process` | `--sidecar-env MOCK_SIDECAR_REPORT=<temp file>` reaches the mock child (report written) while an inherited `MOCK_SIDECAR_RECORD_CONNECTION_STRING` also reaches it; a later duplicate key with a different case wins; two `--sidecar` commands both receive the variables; `GrpcCommandServer::start_with_env` overrides an inherited value for the child, writes the child pidfile, and leaves the parent environment unchanged. |
| `cli_sidecar_env_values_never_echoed` | A credential-shaped value in a valid pair and in malformed pairs never appears in stdout/stderr of failing invocations; errors name `--sidecar-env` and the relevant flag/form. |
| `cli_defaults_unchanged_with_no_new_flags` | With no new flags (and an empty baseline-dir env var) the in-process CSV path and bundled mock keep the lifecycle/query summaries, no `tier=setup` line, and the default redacted report connection strings. |

## Expected outcomes

| Invocation / mode | Result |
| --- | --- |
| `--baseline-dir` missing dir / file / missing required file / malformed JSON | non-zero; stderr names `--baseline-dir` and the offending path; no server starts |
| Baseline override with only the selected tier's file | runs that tier from the override; unselected tier files are not required |
| Query / parameter / function baselines from override | selection and comparisons use the override; unmatched `--case`/`--scenario` fail before any server starts; `--strict-acceptance` counts derive from the override |
| `--baseline-dir` absent or empty env | checked-in `data_dir()/expected/` files; unchanged behavior |
| `--setup-sql` with `--replay` only | usage error naming `--setup-sql` and the query-/parameter-bearing requirement; no server starts |
| `--setup-sql` with `--dm` | usage error naming `--setup-sql` and `--dm` |
| `--setup-sql` missing / empty / comment-only file | usage error naming `--setup-sql` (and the path for missing); no server starts |
| `--setup-sql` valid, `--queries` | setup statements run after lifecycle and replay and before queries; `SUMMARY tier=setup passed=n failed=0`; query tier runs; exit 0 |
| `--setup-sql` valid, `--parameters` only | `SUMMARY tier=setup passed=n failed=0` before the parameter tier; exit 0 |
| `--setup-sql` statement failure | `FAIL  setup statement <k>` plus diagnostics; `SUMMARY tier=setup passed=<k-1> failed=1`; query/parameter tiers skipped; non-zero exit |
| `--setup-sql` connect failure | `FAIL  setup connect` plus DBC diagnostics; `SUMMARY tier=setup passed=0 failed=1`; non-zero exit |
| `--setup-sql` absent | no setup connection and no `SUMMARY tier=setup` line |
| `--sidecar-env` malformed pair | usage error naming `--sidecar-env` and `KEY=VALUE`; value never echoed; no server starts |
| `--sidecar-env` with `--dm` | usage error naming `--sidecar-env` and `--dm` |
| `--sidecar-env` without explicit `--sidecar` (in-process or env-provided list) | usage error naming `--sidecar-env` and `--sidecar`; no server starts and no tier runs |
| `--sidecar-env` valid with `--sidecar` | pairs plus inherited env reach every sidecar child; later duplicate (case-insensitive) wins; parent env unchanged; values never echoed |
| No new flags | existing summaries, report lines, and output unchanged |

## Replay plan

- No `ScenarioDefinition` is added or removed, no `REQUIRED_SCENARIOS` entry
  changes, no baseline is captured or edited, and no `PENDING_REPLAY` entry is
  added or removed: there is no captured ODBC behavior in this task.
- Classification: not applicable to tooling. Every new test is a host-only
  library/CLI fixture (`replay: none`, `portability: host`). Each acceptance
  test is red before implementation (the new public API items and CLI flags do
  not exist) and runs green in its own binary after implementation; no scenario
  is pending against the function-baseline replay.
- Outcome per test: all thirteen acceptance tests are `PENDING_REPLAY` (host
  only) until the coder implements the contract, then replayed green by the
  `harness_driver_options` test binary:
  `parse_sidecar_env_requires_key_value_form_without_echoing_values`,
  `split_setup_sql_splits_on_top_level_semicolons`,
  `baseline_paths_resolve_override_or_checked_in_defaults`,
  `cli_baseline_dir_validation_precedes_server_start`,
  `cli_baseline_dir_overrides_query_parameter_and_function_baselines`,
  `cli_setup_sql_validation_precedes_server_start`,
  `cli_setup_sql_executes_statements_before_query_tier`,
  `cli_setup_sql_failure_reports_diagnostics_and_exits_nonzero`,
  `cli_setup_sql_absent_is_a_noop`,
  `cli_sidecar_env_validation_precedes_server_start`,
  `cli_sidecar_env_reaches_every_sidecar_process`,
  `cli_sidecar_env_values_never_echoed`, and
  `cli_defaults_unchanged_with_no_new_flags`.
- Regression is frozen by the existing suite: `cargo test -q -p
  flex-odbc-test-harness -- --test-threads=1` must stay green after
  implementation.

## Acceptance commands

Red before implementation (missing public API items and flags):

```powershell
cargo test -q -p flex-odbc-test-harness --test harness_driver_options -- --test-threads=1
```

After implementation:

```powershell
cargo test -q -p flex-odbc-test-harness --test harness_driver_options -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
```

## Conflicts / pending

- None. The contract is a tooling decision; no capture or ODBC reference
  contradicts it, so no `docs/archive/deferred.md` deviation is recorded.
- Mock fixture note: the mock's single-statement `exec_direct` path accepts
  unmodeled SELECT text with a default page; the established mock rejection
  trigger is the `FAIL` marker (`select * from missing_table /* FAIL */`,
  returning `HY000`/`mock execute failure`). The setup failure test uses that
  marker; this is the existing mock contract, not a contract change.
- The coder implements the harness API, CLI, and README documentation; the spec
  and `test-harness/tests/harness_driver_options.rs` are the fixture.
