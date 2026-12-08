# Queue runner check wait (Phase 7)

Task: `7-runner-check-wait` (queue lane 2). Branch: `feat/runner-check-wait`.

This is queue-runner infrastructure, not an ODBC entrypoint. There is no ODBC
reference page and no SQL Server capture: the contract below is the
architect-settled behavior for `scripts/queue-runner.ps1`. This task changes
no `sdk/`, `proto/`, samples, `test-data`, baseline JSON, `REQUIRED_SCENARIOS`,
query case, or export-table entry.

**The fixture commit is red on purpose.** `scripts/queue-runner.ps1` has no
`-SelfTestCheckWait` switch and no `Get-CheckWaitMinutes` /
`Wait-ForCheckRegistration` helpers yet, so the self-test mode fails with an
unknown-parameter error and the case file cannot resolve its helpers. The
fixture turns green when odbc-coder adds those in the same PR.

## Problem

`Wait-ForChecks` gave GitHub Actions `18 x 10s = 3 minutes` for a check run to
register. A queued Actions run can take longer, so delivery threw
`CI checks did not register for PR #<pr>` and the task was blocked (PR #207).
The wait must be configurable and longer by default, without weakening the
failed-check gate from #195.

## Behavior contract

### Setting resolution and precedence

Queue-level key `check_wait_minutes` (integer minutes). Script parameter
`-CheckWaitMinutes <int>`; `0` means unset. Resolver
`Get-CheckWaitMinutes($queue)` returns, in order:

1. `-CheckWaitMinutes` when it is greater than `0`;
2. `$queue.check_wait_minutes` when the property is present and greater than
   `0`;
3. `15`.

A negative or zero CLI value and a negative, zero, or absent queue value both
fall through to the next rule. Keep the existing `Get-TaskTimeout` /
`Get-StageTimeout` shape: the parameter wins, then the queue field, then the
default. Read the CLI value unqualified (`$CheckWaitMinutes`), as
`Get-TaskTimeout` reads `$TaskTimeoutMinutes`, so the self-test can set and
restore `$script:CheckWaitMinutes` in its own script scope and have dynamic
lookup expose it to the resolver.

### Two sequential budgets

`Wait-ForChecks` resolves `n = Get-CheckWaitMinutes $queue` once and spends
that budget twice:

1. **Registration budget.** Poll `gh pr checks <pr>` every 10 seconds until the
   output no longer matches `no checks reported`, or the budget expires. On
   expiry throw exactly
   `CI checks did not register for PR #<pr> within <n> minute(s)`.
2. **Completion budget (fresh `n` minutes).** Run
   `gh pr checks <pr> --watch --interval 30` bounded by a new deadline. On
   expiry kill the watch and log it; do not treat expiry as success. Then read
   `gh pr view <pr> --json statusCheckRollup` and apply `Get-CheckVerdict`.
   The verdict, not the watch exit code, decides delivery.

Worst case is `2 x n` minutes (`30` at the default), versus `3` minutes today.
Registration polling stays at 10 seconds; the watch interval stays at 30
seconds.

### Strict verdict (unchanged from #195)

The rollup verdict stays authoritative. Merge only when `Get-CheckVerdict`
returns `Ok = $true`. These all block delivery:

- a `CheckRun` whose `status` is not `COMPLETED`;
- a `CheckRun` whose `conclusion` is not `SUCCESS`, `SKIPPED`, or `NEUTRAL`
  (so `COMPLETED`/`FAILURE`, and a missing conclusion, block);
- a `StatusContext` whose `state` is not `SUCCESS`;
- an unknown `__typename`;
- a null or empty rollup;
- an unreadable rollup (`gh pr view` non-zero exit or empty output), logged as
  `could not read the check rollup (gh pr view exit <code>)`.

On any blocking verdict, keep the existing `checks-failed` progress event and
return `$false`; never merge on a failure, a pending check, or a missing
verdict.

### Self-test mode

Add `[switch]$SelfTestCheckWait` to `scripts/queue-runner.ps1`. Handle it
before the queue is read and before the `-QueueNumber` requirement, so it needs
no `-QueuePath`, queue file, or network. It runs the in-script
`Invoke-CheckWaitSelfTests` cases (they call the runner's functions directly),
prints `all check-wait self-tests passed` and exits `0` on success, and exits
`1` on failure (printing the thrown failure message). The cases print
`PASS <case>` as each case passes and throw on the first failure.

## Self-test case table

The in-script `Invoke-CheckWaitSelfTests` cases in `scripts/queue-runner.ps1`,
no Pester, deterministic fake `Probe` / `Sleep` / `UtcNow`, no real sleep, `gh`,
queue file, or network. Shared fake-clock state lives in a hashtable captured
with `GetNewClosure()`.

| Case | Setup | Expected |
| --- | --- | --- |
| `first-probe-registers` | first `Probe` call returns a real check line | helper returns that result, one probe, `Sleep` never called |
| `registration-succeeds-after-retries` | `Probe` returns `no checks reported` twice, then a real line | helper returns the third result; fake clock advanced 20s |
| `registration-budget-expires` | `WaitMinutes 1`; `Probe` always `no checks reported` | helper returns `$null`; exactly 6 probes (t=0,10,20,30,40,50); clock reaches 60s |
| `setting-precedence` | queue without the field, then `check_wait_minutes = 12`, then CLI override | `15`, then `12`, then the override (`$script:CheckWaitMinutes` set and restored) |
| `completed-failure-blocks` | `COMPLETED`/`FAILURE`, `COMPLETED`/`SUCCESS`, non-`COMPLETED` `CheckRun`s | `Ok = $false`, `Ok = $true`, `Ok = $false` |
| `missing-rollup-blocks` | `Get-CheckVerdict $null` and `@()` | both `Ok = $false` |

`Wait-ForCheckRegistration -PrNumber <string> -WaitMinutes <int> -Probe
<scriptblock> -Sleep <scriptblock> -UtcNow <scriptblock>` is the pure seam:
`Probe` returns `[pscustomobject]@{ Output = <string[]>; Code = <int> }`,
`Sleep` takes seconds, `UtcNow` returns a UTC `[DateTime]`. Poll every 10
seconds, clamped to the remaining time; return the first `Probe` result whose
`Output` does not match `no checks reported`; return `$null` once the deadline
has passed. `Wait-ForChecks` calls it with real `gh`, a real sleep, and the real
clock.

## Run command

```powershell
.\scripts\queue-runner.ps1 -SelfTestCheckWait
```

Expected now (fixture commit): fails, because the switch does not exist.
Expected after implementation: six `PASS` lines, then
`all check-wait self-tests passed`, exit `0`.

## Files

- `scripts/queue-runner.ps1` - the runner and its in-script
  `Invoke-CheckWaitSelfTests` cases.
- `docs/test-specs/phase-7/queue-runner-check-wait.md` - this contract.

## Docs that must change with the implementation (coder/architect)

- `scripts/queue-runner.ps1` header: document `-CheckWaitMinutes` and
  `-SelfTestCheckWait`.
- `docs/queue-lanes.md`: document the queue-level `check_wait_minutes`
  (default `15`), the CLI override, and that delivery waits out registration
  and completion separately.

## Conflicts / pending

- No capture exists, so there is nothing to reconcile with SQL Server.
- The completion-budget kill path runs real `gh` and is not unit-tested; the
  deterministic self-tests cover the pure registration seam and the verdict.
  The verdict path itself is already exercised by the existing behavior and is
  pinned here by `completed-failure-blocks` and `missing-rollup-blocks`.
- Nothing is deferred; this is a small runner-infrastructure change.
