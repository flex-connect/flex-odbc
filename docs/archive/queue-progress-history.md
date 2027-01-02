# Queue progress history

Archived from `docs/developer/queue-progress.md`. Current classification
rules are in
[queue-progress.md](../developer/queue-progress.md#checks-failed-classification).

## Historical delivery failure classification

The `7-dev-flow-timing` analysis (2026-12-10, PR #367) counted 20
`checks-failed` progress events across its 107-delivery window (18.7%). The
queue now holds 109 task records, 101 of them merged; the same 20 events are
18.3% of the 109 records (19.8% of the merged deliveries). The analysis below
classifies every one of them and states whether its category can still occur on
the current workflow. The counts are from the local queue
(`.local/queue/tasks.json`); the attempt logs name the delivery, and the fixing
commit is verified in local git history.

| Task | PR | UTC time | Detail | Classification | Cause and fix |
|---|---|---|---|---|---|
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:19 | `rust-sample`, `csharp-sample`, `java-sample` FAILURE | real defect | `DllDriver` pointer setters called the statically linked `SQLSetStmtAttr`; fixed by `debdad7`, and the gate now runs `--dll --replay` |
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:22 | same | real defect | same |
| `9-sql-fetch-scroll` | #246 | 12-08 12:55:26 | same | real defect | same |
| `9-sql-fetch-scroll` | #246 | 12-08 14:09:21 | no checks in rollup | CI-layout/check-wait | an empty rollup was an immediate failure; `db488db` (#285) makes pending not-failed |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:28 | `build-test` FAILURE | real defect | the DM tier expected a non-empty DBC diagnostic chain; `32792eb` records an empty/ENV-held chain as observed |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:32 | same | real defect | same |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 14:19:35 | same | real defect | same |
| `6-dm-config-failure-diagnostic` | #249 | 12-08 15:22:12 | no checks in rollup | CI-layout/check-wait | `db488db` (#285) |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:06 | `build-test` FAILURE | real defect | the new DM wide-entrypoint test had three successive expectation defects (recordless echo truncation, DM-completed connection string, free the closed DBC); fixed inside `eb8251f` |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:09 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 16:24:12 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:36 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:40 | same | real defect | same |
| `6-dm-wide-entrypoint-case` | #252 | 12-08 17:00:44 | same | real defect | same |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:02 | `java-sample` FAILURE | flaky test | the same commit passed on the user-requested rerun and merged as `1d4199c`; no fixing commit |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:06 | same | flaky test | same |
| `5-sql-copy-desc-hy021` | #271 | 12-08 22:57:10 | same | flaky test | same |
| `7-grpc-only-slice3-fixtures` | #284 | 12-09 04:33:14 | `csharp-sample` IN_PROGRESS, `java-sample` IN_PROGRESS | CI-layout/check-wait | the old runner failed at the completion cap; `db488db` (#285) keeps waiting under the hard cap and the retry passed at 04:55 |
| `8-oauth-custom-scheme` | #357 | 12-10 15:25:36 | Test harness and conformance FAILURE | real defect | the conformance job never built `flex-odbc-oauth-callback`; fixed by `c09e1d5`, squashed in `2860f22` |
| `8-oauth-custom-scheme` | #357 | 12-10 15:25:42 | same | real defect | same |

Totals: **14 real defects, 3 CI-layout/check-wait bugs, 3 flaky tests, 0
superseded events**.

The pre-#304 job ids (`build-test`, `rust-sample`, `csharp-sample`,
`java-sample`) are retired: `#304` split `build-test` into Build, Unit tests,
Client simulator, ABI tests, conformance, and Driver Manager tier, and `#346`
renamed the sample contexts to `Rust sample`, `C# sample`, and `Java sample`.
Sixteen of the twenty events were reported under one of those retired names, so
they cannot recur as written; each also had a real cause above, which is why no
event is classified as superseded here. A future event is `superseded` only
when it is unresolved and every failing context is retired (the runner's rule
below).

### Reproduction verdicts on current `HEAD`

- **Sample job failures (#246, #271).** Not reproducible. `#246`'s
  `SQL_INVALID_HANDLE` root cause was fixed by `debdad7`, and the current gate
  and CI exercise the same path: `scripts/test.ps1` runs `dll-replay-rust`, and
  each sample CI job runs `flex-odbc-test-harness.exe --dll <test dll> --replay
  --queries`. `#271`'s Java failure has no recorded cause (the attempt log
  only names the context) and the same commit passed on rerun; the Java sample
  job is unchanged and no `checks-failed` event occurred after `#357`; the 13
  merged first-run passes are #361-#370, #388, #389, and #393. No defect is
  evidenced, so nothing was changed; the three sample jobs stay parallel
  (`rust-sample`, `csharp-sample`, and `java-sample` each `needs: build` only).
- **Conformance helper/artifact gap (#357).** Fixed and not reproducible.
  `.github/workflows/ci.yml`'s conformance job built
  `flex-odbc-oauth-callback` with the comment that a separate-binary fixture is
  not built by `cargo test`, before the harness tests; the Build job staged
  `flex-odbc-oauth-callback.exe` in the `flex-odbc-binaries` artifact.
  `scripts/test.ps1` also built the crate before the workspace suite. The
  fixing commit is `c09e1d5` (in `2860f22`). The callback helper and
  custom-scheme redirects were removed by `8-remove-oauth-custom-scheme` (owner
  decision 2026-12-17), so the helper build/staging no longer exists.
- **IN_PROGRESS/no-rollup timing (#246, #249, #284).** Fixed and not
  reproducible. `Get-CheckVerdict` classifies a null or empty rollup and any
  non-`COMPLETED` / `PENDING` / `EXPECTED` check as pending, not failed;
  `Wait-ForChecks` keeps polling to a hard cap of one more
  `check_wait_minutes` instead of failing at the completion budget. The
  `-SelfTestCheckWait` cases `pending-is-not-failed`, `missing-rollup-is-pending`,
  and `registration-budget-expires` pin the behavior. The fix is `db488db`
  (#285); the later `#291`/`#326` work added triage on top.
- **`build-test` failures (#249, #252).** The context is superseded by `#304`,
  but the underlying defects were real and are fixed by `32792eb` and the
  commits squashed into `eb8251f`. They cannot reproduce on the current
  workflow because no job reports the `build-test` context.

### Classifier output on the 20-event history

On the 20-event history the classifier prints 6 deliveries with a failure,
first-run real 3 / retried 2 / check-wait 1, and events real 8 / retried 9 /
check-wait 3, all recovered.

## Gate timing against c33206e

`c33206e` (#334) added `scripts/gate.ps1`, the docs-only skip, and
`test.ps1 -Parallel`. The progress events measure the result without `gh`:
`gate-start` to `gate-done` is one gate run, and `coder-start` to `gate-done`
is the coding-to-green interval. The run is reproducible with `-Progress`; no
timing is stored outside the task record.

- **Before** (the 2026-12-10 baseline over 88 merged tasks, taken before
  `gate.ps1` existed): gate step median 5.6 min (n=38, p90 7.2 min); coder
  writing median 9-10 min (n=12); 29 of 87 deliveries were docs-only or
  trivial (CI checks at or under 1 min).
- **After** (tasks merged since `c33206e`, full gate runs only; targeted
  affected-tests gates and reviewer events excluded): 10 runs, median 3.3 min,
  range 2:47-5:22. Docs-only deliveries (#342, #349, #351) spent 0:19-0:55 in
  delivery because the gate skipped every stage.
- **Coder to green** has only five complete `coder-start`→`gate-done` records
  in the after window (4:12, 5:43, 6:29, 14:14, and 18:29; median 6:29),
  because docs-only tasks and targeted affected-tests gates have no such
  interval. That small, mixed sample is not comparable to the 9-10 minute
  pre-change median (n=12); treat it as directional and use the direct gate
  split below as the reliable measurement.
- The parallel mode overlaps the independent test tiers and the harness matrix,
  which is where the measured saving sits; `fmt` and `clippy` stay serial in
  `gate.ps1`. The docs-only skip removes the gate entirely for the delivery
  window listed above.

A direct same-commit run on `bba330b` (warm `target/`, so `fmt`, `clippy`, and
the first cargo build were already cached) splits the remaining wall clock:

| Stage | `gate.ps1 -Sequential` | `gate.ps1` (parallel, throttle 4) |
|---|---:|---:|
| `fmt` | 0:01 | 0:01 |
| `clippy` | 0:01 | 0:01 |
| cargo build | 0:01 | 0:02 |
| workspace suite | 2:49 | 1:05 |
| sample builds (C#, Java) | 0:13 | 0:13 |
| replay/queries (harness matrix) | 0:49 | 0:20 |
| export check | 0:01 | 0:01 |
| **`test.ps1` total** | **3:54** | **1:40** |
| **`gate.ps1` total** | **3:56** | **1:42** |

The suite and the harness matrix are 93% of the sequential test phase and 85%
of the parallel one; `fmt`, `clippy`, the cargo build, and the export check are
seconds. Parallel mode cuts the two heavy stages from 169s to 65s and from 49s
to 20s. A cold `target/` moves most of the wall clock into the build and the
first suite target, which is why the cached numbers are a floor, not a budget.
