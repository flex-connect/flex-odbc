# Java strict acceptance (Phase 0, task `java-strict-acceptance`)

The Java sample is the strict showcase and performance target (ADR 0015 §1).
This slice makes the required Java job run the epic's acceptance bar with zero
skips: lifecycle step 0, every replayable function-baseline scenario, the full
extended query fixture (all ten checked-in query cases), and the parameter
cases. The acceptance asserts the pass/pending/failed counts derived from the
loaded fixtures, never a literal scenario count, and exposes Java-only
deviations through a `JAVA_PENDING` visibility list that starts empty.

This is harness, script, and CI tooling. No ODBC entrypoint, wire message,
SQLSTATE surface, or `samples/` file changes. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, `sdk/`, or `proto/`
changes: there is no capture, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS`
change, no `PENDING_REPLAY` change, and no baseline edit. `JAVA_PENDING` is a
visibility list, not a skip: it is added empty and never suppresses a scenario.

## Reference

- **No Microsoft ODBC reference page applies.** This task changes the harness
  CLI, the Java CI job, and its scripts; it does not change an ODBC entrypoint,
  return code, or SQLSTATE. There is no Returns table, SQLSTATE table, or
  argument rule to copy, and no capture is the oracle. Behavior is owned by
  ADR 0015 §1, §3, and §8.
- `docs/adr/0015-sample-implementations-and-conformance-tiers.md` §1 (Java is
  the strict showcase and performance target; the expanded bar is the Java
  epic's definition of done), §3 (the unified run: lifecycle step 0, function
  replay, parameters folded into the query tier, remaining query cases;
  filtered runs are not CI acceptance), §8 "Acceptance bar" (no literal
  scenario count; coverage tests assert the replayable set, the acceptance run
  asserts the pass/pending/failed counts) and "Java-only deviations" (the
  `JAVA_PENDING` visibility list).
- `docs/archive/deferred.md` 2026-12-14 "Java query wave covers the extended fixture
  locally; the required CI bar stays pinned" (the pinned `case:` list this
  slice removes) and 2026-12-13 "Java epic" (the strict zero-skip scope).
- Prior fixtures: `docs/test-specs/phase-0/harness-one-run.md` (the unified run,
  hidden aliases, stable `SUMMARY` lines, and the parity guard this task
  extends) and `docs/test-specs/phase-0/java-query-fixture-coverage.md` (the
  ten query cases the Java catalog now serves).

## Reference digest

Verbatim from ADR 0015 §1, the owner direction and the role table row:

```text
- the Java sample must pass conformance and, on top of that, serve as the
  performance target and the showcase implementation;
```

```text
| Java sample | Strict conformance, showcase, performance target | Strict (current tiers) |
```

```text
The expanded strict acceptance bar — every replayable function scenario plus
the extended query fixture, its parameter cases, and lifecycle step 0 with zero
skips, the H2 backend and default, and the `JAVA_PENDING` policy — is the
follow-on Java epic's definition of done (recorded in `docs/archive/deferred.md`).
Until that epic lands, the required Java job keeps its current strict tiers and
stays green; only enforcement of the expanded bar is deferred.
```

Verbatim from ADR 0015 §3:

```text
No tier flag means one harness run, in order:

1. lifecycle checks (step 0);
2. the function-baseline scenarios (794 flex/portable scenarios, of which 72
   are global `PENDING_REPLAY`, leaving 722 runnable);
3. the parameterized query cases folded in from the parameter tier;
4. the remaining query cases.
```

```text
`--case <name>` selects query cases and `--scenario <name>` selects function
scenarios for bisection; a no-match is an error, and filtered runs are not CI
acceptance.
```

Verbatim from ADR 0015 §8, "Acceptance bar" and "Java-only deviations":

```text
- **Acceptance bar.** The Java epic accepts when every replayable function
  scenario passes, plus the query fixture, its parameter cases, and lifecycle
  step 0 with zero skips. There is no literal scenario count in the bar: the
  harness's coverage tests assert the replayable set, and the acceptance run
  asserts the pass/pending/failed counts.
```

```text
- **Java-only deviations.** Java may not add a global `PENDING_REPLAY` entry.
  An unavoidable Java-only deviation goes to a separate `JAVA_PENDING` list
  with a coverage test, while the global list stays
  capture-versus-reference only. `JAVA_PENDING` is a visibility list, not a
  skip mechanism: it starts empty, and any entry covering a replayable
  scenario fails the acceptance run, so a deviation is owner-approved rather
  than a silent skip.
```

The digest is silent on the flag spelling, the rejection message wording, and
the script/action input names; the settled design below pins them. No capture
or reference ambiguity is involved.

## Scenarios

The CLI scenarios are in `test-harness/tests/one_run_cli.rs` and spawn the
binary through `env!("CARGO_BIN_EXE_flex-odbc-test-harness")`. The coverage
scenarios are `#[cfg(test)]` tests in
`test-harness/src/function_baseline_replay.rs`. All are fast (no full replay)
and run under `--test-threads=1`.

| # | Scenario | Test | What it proves |
|---|---|---|---|
| 1 | strict flag in help | `help_hides_deprecated_aliases` | `--help` exits 0 and offers `--strict-acceptance`, `--case <name>`, and `--scenario <name>`; none of `--replay`, `--queries`, `--parameters` appears |
| 2 | tier-alias rejection | `strict_acceptance_rejects_tier_aliases` | `--strict-acceptance` with each of `--replay`, `--queries`, `--parameters` exits nonzero, is a recognized flag, and names the alias and the unified-run requirement |
| 3 | `--case` rejection | `strict_acceptance_rejects_case_selection` | strict with `--case customer_types` exits nonzero and names `--case` and the unified-run requirement |
| 4 | `--scenario` rejection | `strict_acceptance_rejects_scenario_selection` | strict with `--scenario x` exits nonzero and names `--scenario` and the unified-run requirement |
| 5 | `--allow-unsupported` rejection | `strict_acceptance_rejects_allow_unsupported` | strict with `--allow-unsupported` exits nonzero and names `--allow-unsupported` and the unified-run requirement |
| 6 | `--dm` rejection | `strict_acceptance_rejects_driver_manager` | strict with `--dm --dsn` exits nonzero and names `--dm` |
| 7 | explicit-sidecar requirement | `strict_acceptance_requires_an_explicit_sidecar` | strict with no `--sidecar` (ambient `FLEX_ODBC_CONFORMANCE_SIDECARS` cleared) exits nonzero and states the explicit `--sidecar` requirement |
| 8 | Java CI pin | `required_java_job_uses_strict_acceptance` | the `samples_java:` block uses the sample-conformance action, carries `strict-acceptance: 'true'`, and has no `case:`; the action, `sample-conformance.ps1`, `harness-parity.ps1`, and `test.ps1` carry the new input/switch/flag |
| 9 | `JAVA_PENDING` membership | `java_pending_entries_name_real_flex_portable_scenarios` | every entry names a real flex/portable catalog scenario with a non-empty reason |
| 10 | `JAVA_PENDING` is not a skip | `java_pending_entries_do_not_cover_replayable_scenarios` | no entry classifies as `ReplayStatus::Replayable` |
| 11 | `JAVA_PENDING` starts empty | `java_pending_is_empty` | the list is empty, so adding an entry is deliberate |
| 12 | coverage count | `replay_coverage_matches_the_pinned_replayable_set` | `replay_coverage(&document()).replayable` equals the pinned replayable list length (the classify-derived set that `replayable_scenarios_are_the_expected_set` pins to the literal list), and `replayable + pending` equals the flex/portable scenario count |

## Expected outcomes

| # | Expected |
|---|---|
| 1 | exit 0; the usage synopsis (the first blank-line-separated `--help` block) contains `--strict-acceptance`, `--case <name>`, `--scenario <name>`; the whole stdout contains none of the three alias literals |
| 2 | for each alias: nonzero exit; stderr does not contain `unknown argument '--strict-acceptance'`; it contains `--strict-acceptance`, the alias, and `unified` |
| 3 | nonzero exit; recognized flag; stderr contains `--strict-acceptance`, `--case`, and `unified` |
| 4 | nonzero exit; recognized flag; stderr contains `--strict-acceptance`, `--scenario`, and `unified` |
| 5 | nonzero exit; recognized flag; stderr contains `--strict-acceptance`, `--allow-unsupported`, and `unified` |
| 6 | nonzero exit; recognized flag; stderr contains `--strict-acceptance` and `--dm` |
| 7 | nonzero exit; recognized flag; stderr contains `--strict-acceptance`, `--sidecar`, and `explicit` |
| 8 | `samples_java` block contains `./.github/actions/sample-conformance` and `strict-acceptance: 'true'` and does not contain `case:`; `action.yml` declares `strict-acceptance:` with `default: 'false'`; `sample-conformance.ps1` contains `StrictAcceptance` and `--strict-acceptance`; `harness-parity.ps1` and `test.ps1` contain `--strict-acceptance` |
| 9 | every `JAVA_PENDING` entry resolves in the catalog, is flex/portable, and has a non-empty reason (vacuously true while empty) |
| 10 | no `JAVA_PENDING` entry's `classify_scenario` is `ReplayStatus::Replayable` (vacuously true while empty) |
| 11 | `JAVA_PENDING.is_empty()` |
| 12 | `coverage.replayable == <classify-derived Replayable count>` (the pinned membership test ties that derivation to the checked-in literal list); `coverage.replayable + coverage.pending == <flex/portable scenario count>`; no literal count is written |

## Test pin (normative)

1. **`JAVA_PENDING` symbol.** Add
   `pub const JAVA_PENDING: &[(&str, &str)] = &[];` in
   `test-harness/src/function_baseline_replay.rs`, beside `PENDING_REPLAY`. It
   starts empty. It is a visibility list: `replay_coverage`,
   `replay_document_with`, and the strict acceptance path never read it, and it
   never produces a skip. The global `PENDING_REPLAY` stays
   capture-versus-reference only.
2. **`replay_coverage` symbol.** Add a pure
   `pub fn replay_coverage(document: &BaselineDocument) -> ReplayCoverage`
   returning `ReplayCoverage { pub replayable: usize, pub pending: usize }`.
   It counts only scenarios where `replay_policy_allows` holds: `replayable`
   is the `classify_scenario == Ok(ReplayStatus::Replayable)` count and
   `pending` is the `Ok(ReplayStatus::Pending(_))` count. It executes nothing
   and reads no baseline beyond `document`.
3. **`--strict-acceptance` CLI flag.** New parser flag in
   `test-harness/src/main.rs`. It is legal **only** for the unified run and
   **only** with an explicit `--sidecar`; each rejection is an error that names
   `--strict-acceptance` and the conflicting option/requirement:
   - with `--replay`, `--queries`, or `--parameters`: names the alias and
     `unified`;
   - with `--case`: names `--case` and `unified`;
   - with `--scenario`: names `--scenario` and `unified`;
   - with `--allow-unsupported`: names `--allow-unsupported` and `unified`;
   - with `--dm`: names `--dm`;
   - with no explicit `--sidecar` (the in-process CSV server, or a list read
     only from the environment, is not acceptance): names `--sidecar` and
     `explicit`.

   The flag must be recognized, never the current
   `unknown argument '--strict-acceptance'`. All rejections happen before any
   server starts. `usage()` must offer `--strict-acceptance` while keeping the
   three ancestors hidden.
4. **Strict acceptance counts.** With `--strict-acceptance`, for each sidecar
   the unified run verifies the counts it derives from the loaded fixtures (no
   literal count anywhere):
   - lifecycle: passed (step 0 did not fail);
   - replay: `failed == 0`, `skipped == 0`,
     `passed == replay_coverage(<document>).replayable`,
     `pending == replay_coverage(<document>).pending`;
   - queries: `failed == 0`, `passed == <all loaded query cases>`;
   - parameters: `failed == 0`, `passed == <all loaded parameter cases>`.

   Any mismatch prints a line containing `strict acceptance` and exits
   nonzero. The existing `SUMMARY tier=...` lines are unchanged.
5. **CI and script wiring.**
   - `.github/workflows/ci.yml`'s `samples_java:` job drops its
     `case: 'country_revenue,customer_types,order_types'` line and passes
     `strict-acceptance: 'true'` to `./.github/actions/sample-conformance`.
   - `.github/actions/sample-conformance/action.yml` declares a
     `strict-acceptance` input, `required: false`, `default: 'false'`, mapped
     to the script.
   - `scripts/sample-conformance.ps1` gains `-StrictAcceptance` (mutually
     exclusive with `-AllowUnsupported` and `-Case`); the strict path runs the
     unified form plus `--strict-acceptance` with the sidecar. The default
     strict (non-starter) path also uses the unified form.
   - `scripts/test.ps1` runs the `replay-java` and `lifecycle-java` waves with
     `--strict-acceptance` when no `-Case` is given.
   - `scripts/harness-parity.ps1` adds `--strict-acceptance` to its unified
     mock run (the `--replay` alias parity run stays as it is).

## Replay plan and classification

- `DriverApi` methods needed: none. This task changes no ODBC behavior and no
  replay mapping.
- New `ScenarioDefinition`s: none. `REQUIRED_SCENARIOS` entries added or
  removed: none. `PENDING_REPLAY` entries added or removed: none.
- Classification: every scenario here is host-only tooling/tests
  (`replay: none`, `portability: host`); none is a flex/portable golden
  scenario, so nothing enters the replay set or `PENDING_REPLAY`. There is no
  capture, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY` entry, and no
  `test-data/expected/*` or `*-baselines.json` change. The strict acceptance
  run replays the existing flex/portable set green (zero skips); the
  `JAVA_PENDING` list starts empty.
- Per-scenario outcome: rows 1-12 are red before implementation (exact state
  below) and green after the coder adds `--strict-acceptance`, `JAVA_PENDING`,
  `replay_coverage`, and the CI/script wiring. The fixtures are the oracle; no
  capture, mock baseline, SQL Server baseline, or ODBC reference is involved.

## Red state captured on this branch (fixture in place)

The lib test target does not compile until the coder adds the two symbols:

```text
error[E0425]: cannot find value `JAVA_PENDING` in this scope
    --> test-harness\src\function_baseline_replay.rs:4879:31
error[E0425]: cannot find value `JAVA_PENDING` in this scope
    --> test-harness\src\function_baseline_replay.rs:4899:26
error[E0425]: cannot find value `JAVA_PENDING` in this scope
    --> test-harness\src\function_baseline_replay.rs:4917:13
error[E0425]: cannot find function `replay_coverage` in this scope
    --> test-harness\src\function_baseline_replay.rs:4925:24
error: could not compile `flex-odbc-test-harness` (lib test) due to 4 previous errors
```

The CLI integration target compiles and is red at runtime because the binary
does not yet accept the flag and CI still pins `case:`:

```text
thread 'strict_acceptance_rejects_case_selection' panicked at test-harness\tests\one_run_cli.rs:176:5:
--strict-acceptance must be a recognized flag: unknown argument '--strict-acceptance'
test result: FAILED. 5 passed; 8 failed; 0 ignored; 0 measured; 0 filtered out
```

The eight failures are `help_hides_deprecated_aliases` (help lacks
`--strict-acceptance`), the six strict rejection tests (all hit the
`unknown argument` guard), and `required_java_job_uses_strict_acceptance` (the
Java job still pins `case:` and the scripts lack the flag). The five passing
tests are the pre-existing ones.

## Acceptance commands

Run from the lane worktree root in PowerShell.

```powershell
cargo test -q -p flex-odbc-test-harness --test one_run_cli -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --lib -- --test-threads=1
```

After implementation both targets are green. The full cross-implementation
proof builds the Java sidecar and runs the required Java job's strict unified
form locally:

```powershell
mvn -B -q -f samples\java-sample\pom.xml package -DskipTests
target\debug\flex-odbc-test-harness.exe --library --strict-acceptance `
  --sidecar "java -XX:TieredStopAtLevel=1 -XX:+UseSerialGC -jar samples\java-sample\target\java-sidecar.jar"
```

The CI `samples_java` job runs the same strict acceptance through
`./.github/actions/sample-conformance` with `strict-acceptance: 'true'`.

## Conflicts / pending

- **No reference/capture conflict.** The digest owns the acceptance bar and the
  `JAVA_PENDING` policy; the flag spelling, message fragments, and script input
  names are tooling decisions pinned above. No capture is the oracle and no
  `docs/archive/deferred.md` deviation is required.
- **The Java CSV evaluator gap is out of scope.** The 2026-12-14 deferred entry
  for the CSV `QueryEvaluator` is independent: the required job runs the H2
  backend (the shipped default, ADR 0015 §8), whose catalog serves all ten
  query cases. This slice does not add CSV row models.
- **The coder owns the implementation.** The fixtures pin the symbols, the
  flag's rejection messages, the derived counts, and the CI/script wiring; the
  `samples/` tree is untouched by this task.
