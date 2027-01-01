# Unified harness run, hidden aliases, and the conformance parity guard (Phase 0)

This spec covers task `0-harness-one-run`: one harness invocation that runs
every tier, the deprecated-but-accepted tier aliases, the new `--scenario`
selector, stable per-tier `SUMMARY` lines, and the CI parity guard. It is
harness and CI tooling, not an ODBC entrypoint. There is no SQL Server capture,
no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, and no baseline edit.
Nothing under `tools/sqlserver-baseline/`, `test-data/expected/`, or
`docs/archive/deferred.md` changes.

## Normative sources

- The task's settled contract: the architect owns the unified-run, alias,
  `--scenario`, summary-line, and parity decisions reproduced below.
- `docs/test-specs/phase-0/harness-unsupported.md`: the existing `--case`,
  `--allow-unsupported`, tier, and output semantics this task extends.
- ADR 0015 §8: the Java sample keeps the extended `--replay --queries
  --parameters` bar (the follow-on Java epic), so its legacy-alias use is
  documented, not a defect.
- No Microsoft ODBC reference page applies: this task changes no ODBC
  entrypoint, return code, or SQLSTATE. The Reference digest is therefore not
  applicable (the reference decides ODBC behavior; this is CLI behavior).

## CLI contract

### Unified run

With no tier flag the run is unified: one invocation runs, in order,

1. lifecycle step 0,
2. the function-baseline replay tier,
3. the query tier,
4. the parameter tier.

The lifecycle is step 0 of **every** run, on both the in-process CSV path and
the `--sidecar` path, before any tier. A run that selects tiers (below) still
executes the lifecycle first.

### Deprecated hidden aliases

`--replay`, `--queries`, and `--parameters` are still accepted and still select
exactly their legacy tier(s); they may combine. They are hidden from `--help`:
the literal strings `--replay`, `--queries`, and `--parameters` do not appear
anywhere in `usage()` output. The unified form (no alias) selects all three
tiers.

### `--scenario <name>`

- Repeatable; each occurrence takes one exact, case-sensitive function-baseline
  scenario name.
- Selects function-baseline scenarios exactly like `--case` selects query
  cases.
- Valid only for a replay-bearing run (unified, or `--replay`). With no
  replay-bearing tier it is a usage error naming `--scenario` and saying it
  requires a replay-bearing run.
- Every name must exist. Unmatched names are an error that lists every
  unmatched name, raised **before any server starts** (no sidecar is spawned,
  in-process server is not started).

### `--case <name>`

Unchanged meaning: valid only for a query-bearing run (unified, or
`--queries`). Any other combination is a usage error naming `--case` and
stating it requires a query-bearing run.

### `--allow-unsupported`

Valid only for a replay-bearing run (unified or `--replay`). The in-process CSV
server still rejects it with `declares no unimplemented functions` (it declares
no unimplemented functions).

### Stable per-tier summary lines

Each tier that runs prints exactly one line, in the form
`SUMMARY tier=<tier> passed=<n> failed=<n>` with the replay tier adding
`pending=<n> skipped=<n>`:

```text
SUMMARY tier=lifecycle passed=<n> failed=<n>
SUMMARY tier=replay passed=<n> failed=<n> pending=<n> skipped=<n>
SUMMARY tier=queries passed=<n> failed=<n>
SUMMARY tier=parameters passed=<n> failed=<n>
```

`skipped` is `0` when no skip is in effect. The human `PASS`/`FAIL`/`PEND`
lines stay. The summary lines are the machine surface scripts and CI parse.

### Parity script and CI guard

- New `scripts/harness-parity.ps1` runs the unified form and the `--replay`
  alias against the strict mock sidecar; both must exit 0.
- It parses `SUMMARY tier=replay ...` from each run and fails when the
  replay `passed`/`pending`/`failed`/`skipped` counts differ.
- It asserts the unified output also carries the `lifecycle`, `queries`, and
  `parameters` `SUMMARY` lines.
- `.github/workflows/ci.yml`'s `conformance` job runs this script, and that job
  block passes none of `--replay`, `--queries`, or `--parameters` directly.
  This is the stated guard against a required job using an alias.

### Documented exceptions (not defects)

- The reduced Rust/C# starter jobs and the ABI/in-process query tier keep using
  `--queries --case customer_types --case longvarchar_20kb`.
- The Java sample job stays on `--replay --queries --parameters` (ADR 0015 §8:
  the extended bar is the follow-on Java epic).

## Parity definition

`cargo run -q -p flex-odbc-test-harness -- --library` and the same command with
`--replay` MUST report equal replay `passed`/`pending`/`failed`/`skipped`
totals. A full in-process run still fails overall on the reduced starter's
unimplemented tiers, so parity is about the replay `SUMMARY` counts, not the
process exit status. The script compares the replay summary only.

## Acceptance matrix

All cases are in `test-harness/tests/one_run_cli.rs`, spawn the binary through
`env!("CARGO_BIN_EXE_flex-odbc-test-harness")`, and read repo files relative to
`env!("CARGO_MANIFEST_DIR")/..`. They are fast (no full replay) and run under
`--test-threads=1`.

| Test id | Assertion |
| --- | --- |
| `help_hides_deprecated_aliases` | `--help` exits 0; stdout carries the unified usage substring `[--case <name>]... [--scenario <name>]...`; stdout contains none of `--replay`, `--queries`, `--parameters`. |
| `unknown_scenario_is_an_error` | `--library --scenario no_such_scenario_xyz` exits non-zero, stderr names `unknown function scenario` and the bad name, and returns promptly (the unmatched-name check precedes any server start). |
| `case_requires_query_bearing_run` | `--library --replay --case customer_types` exits non-zero with a message naming `--case` and stating it requires a query-bearing run (stderr contains `--case`, `requires`, and `query-bearing`). |
| `scenario_requires_replay_bearing_run` | `--library --queries --scenario x` exits non-zero with a message naming `--scenario` and saying it requires a replay-bearing run. |
| `deprecated_alias_still_runs` | `--library --queries --case customer_types` exits 0, prints `SUMMARY tier=queries passed=1 failed=0`, prints one `SUMMARY tier=lifecycle ... failed=0` line (lifecycle is step 0), and prints no `SUMMARY tier=replay` (the alias selects only its tier). |
| `required_conformance_job_uses_parity_not_alias` | The `conformance:` job block in `.github/workflows/ci.yml` invokes `scripts/harness-parity.ps1` and contains none of `--replay`, `--queries`, `--parameters`; `scripts/harness-parity.ps1` exists, references `--replay`, parses `SUMMARY tier=replay`, and asserts `SUMMARY tier=lifecycle` (the unified run). |

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every new test is a host-only CLI
  / CI fixture (`replay: none`, `portability: host`) and runs green in its own
  binary after implementation. No SQL Server capture and no deviation entry.
- Regression is frozen by `cargo test -q -p flex-odbc-test-harness --
  --test-threads=1`, which must stay green (the existing `cli_usage` and
  `grpc_conformance` tests keep their assertions).

## Acceptance commands

Red before implementation (the binary rejects `--scenario`, prints aliases in
`--help`, has no `SUMMARY` lines, and has no parity script):

```powershell
cargo test -q -p flex-odbc-test-harness --test one_run_cli -- --test-threads=1
```

After implementation:

```powershell
cargo test -q -p flex-odbc-test-harness --test one_run_cli -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
```

`scripts/harness-parity.ps1` is exercised by the CI `conformance` job; it needs
the strict mock sidecar built (`cargo build -p flex-odbc-test-harness`).

## Conflicts / pending

- None. The contract is a tooling decision, and no capture contradicts it; the
  reference is silent on harness CLI shape, so no `docs/archive/deferred.md` deviation
  is recorded.
- The parity script and the CI edit are implemented by the coder; the spec and
  `test-harness/tests/one_run_cli.rs` are the fixture.
