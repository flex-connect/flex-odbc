# Queue runner split (Phase 11, tooling)

Plan task: `11-queue-runner-split`. Branch `feat/queue-runner-split`, lane 1.
Owner-approved 2026-12-18 (Grok 07 A8 follow-up).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL, no Reference digest, no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec; the coder performs the split and
updates `scripts/queue-runner.ps1`, `scripts/queue-runner/`,
`docs/developer/queue-lanes.md`, and `docs/developer/ai-assisted-development.md`.

## Scope

In scope (pure move, no logic or behavior change):

1. Split `scripts/queue-runner.ps1` (9,321 lines, 216 top-level `^function `
   definitions at `origin/main` `b5e14726`) into dot-sourced function
   submodules under `scripts/queue-runner/` (a child folder, not the `scripts/`
   root).
2. Keep `scripts/queue-runner.ps1` as the entry point and keep the dot-source
   contract: `scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`,
   `scripts/queue-feeder.ps1`, and `scripts/audit.ps1` dot-source
   `queue-runner.ps1` and must still get every function.
3. Keep every `-SelfTest*` switch and its cases passing; keep PowerShell (no
   Python, no OO classes).
4. Add a deterministic structural verification (`-SelfTestSplit`) that asserts
   function coverage, submodule purity, the entry-point contract, the
   dot-source contract, and reload coverage.
5. Update `docs/developer/queue-lanes.md` and `docs/developer/ai-assisted-development.md` for the
   new layout.

Out of scope:

- No behavior, logic, SQLSTATE, wire-protocol, or baseline change.
- No new dependencies, no Python, no PowerShell classes.
- No edit to `scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`,
  `scripts/queue-feeder.ps1`, `scripts/audit.ps1`,
  `scripts/gate.ps1`, `scripts/PSScriptAnalyzerSettings.psd1`, or
  `.github/workflows/ci.yml`.
- No change to `tools/sqlserver-baseline/`, `test-data/expected/`, or
  `docs/archive/deferred.md`.
- No line-budget assertion (owned by `11-rs-line-budget`).

## Target layout

### Entry point: `scripts/queue-runner.ps1`

The entry point keeps, in this order:

1. The comment-based help (`.SYNOPSIS`, `.DESCRIPTION`, `.NOTES`, `.EXAMPLE`).
   Update `.EXAMPLE`/`.NOTES` to mention `-SelfTestSplit` and the submodule
   layout; help text may change, function bodies may not.
2. `[CmdletBinding()] param(...)` with every existing parameter plus
   `[switch]$SelfTestSplit`. The param block stays in the entry point because
   the shared runner `scripts/run-script-selftests.ps1` parses it for
   `-SelfTest*` switches. The 21
   parameters are: `QueuePath`, `ClaudePath`, `QueueNumber`,
   `SelfTestCheckWait`, `SelfTestRebalance`, `SelfTestLaneWorktree`,
   `SelfTestRepair`, `SelfTestTooling`, `SelfTestTriage`,
   `SelfTestGracefulStop`, `SelfTestProcessReap`, `SelfTestFixtureFreeze`,
   `SelfTestSplit`, `NoTriageOnBlock`, `StopAfterCurrent`, `GracefullyStop`,
   `Once`, `Status`, `All`, `Diagram`, `Progress`.
3. `#requires -Version 7`.
4. `$ErrorActionPreference = 'Stop'`.
5. The git environment cleanup loop (`GIT_DIR`, `GIT_WORK_TREE`,
   `GIT_INDEX_FILE`, `GIT_COMMON_DIR`, `GIT_PREFIX`).
6. The dot-source of `harness-invocation.ps1`.
7. The top-level `$script:` state: `$script:LogPath = ''`,
   `$script:PrCommitCache = @{}`, `$script:CiExcerptCache = @{}`,
   `$script:DrainRequested = $false`, `$script:InterruptCount = 0`,
   `$script:CurrentTaskId = ''`,
   `$script:TriageEnabled = -not [bool]$NoTriageOnBlock`,
   `$script:ArchitectRepairLimit = 3`,
   `$script:IdenticalDeliveryFingerprints = 2`,
   `$script:CiExcerptMaxChars = 3000`, `$script:ToolingRepairLimit = 1`,
   `$script:ReloadCheckPending = $false`,
   `$script:FlexJobObjectTypeLoaded = $false`.
8. `$RepoRoot = Split-Path -Parent $PSScriptRoot`,
   `$script:PrimaryRoot = Split-Path -Parent $PSScriptRoot`,
   `$script:ScriptRoot = $PSScriptRoot` (new; the `scripts/` directory),
   `$script:RunnerScriptPath = $PSCommandPath`.
9. The `$QueuePath` resolution
   (`$ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($QueuePath)`)
   and `$script:QueueNumberSet = $PSBoundParameters.ContainsKey('QueueNumber')`.
10. Explicit dot-source lines for every submodule under `scripts/queue-runner/`,
    in this order: `queue-store.ps1`, `task-state.ps1`, `claude-invoke.ps1`,
    `lane-loop.ps1`, `delivery.ps1`, `triage.ps1`, `briefs.ps1`,
    `progress.ps1`, `selftest.ps1`. Each submodule is dot-sourced exactly once.
11. `$script:RunnerScriptHash = Get-RunnerScriptHash` (after the dot-sources,
    because `Get-RunnerScriptHash` lives in `lane-loop.ps1`).
12. The `Invoke-QueueRunnerMain` definition. Its body is unchanged except for
    one new dispatch block for `$SelfTestSplit` (same try/catch pattern as the
    other switches: call `Invoke-SplitSelfTests`, print
    `all split self-tests passed`, `exit 0`; on failure print the exception
    message, `exit 1`). The nine existing `-SelfTest*` dispatch blocks stay.
13. The final guard
    `if ($MyInvocation.InvocationName -ne '.') { Invoke-QueueRunnerMain }`.

### Submodules: `scripts/queue-runner/*.ps1`

Nine files: `queue-store.ps1`, `task-state.ps1`, `claude-invoke.ps1`,
`lane-loop.ps1`, `delivery.ps1`, `triage.ps1`, `briefs.ps1`, `progress.ps1`,
`selftest.ps1`.

- Each submodule contains only top-level function definitions and comments: no
  `param` block, no `#requires`, and no top-level executable statements (no
  assignments, calls, dot-sources, `if`, `foreach`, etc.). Nested helper
  functions inside a function are allowed (the existing self-tests use them).
- No submodule may rely on `$PSScriptRoot` resolving to `scripts/`; inside a
  submodule `$PSScriptRoot` is `scripts/queue-runner`. Use `$script:ScriptRoot`
  (set by the entry point) or `Split-Path -Parent $PSScriptRoot`.
- The only existing function body that changes is `Test-FixtureFreezeForTask`:
  `Join-Path $PSScriptRoot 'check-fixture-freeze.ps1'` becomes
  `Join-Path $script:ScriptRoot 'check-fixture-freeze.ps1'`.
- No new dependencies, no Python, no PowerShell classes.

### Function mapping

Every function currently defined in `scripts/queue-runner.ps1` is defined
exactly once across the entry point plus submodules; no function is dropped,
duplicated, or renamed. `Invoke-QueueRunnerMain` stays in the entry point. Two
new functions are required: `Get-RunnerScriptHash` (in `lane-loop.ps1`) and
`Invoke-SplitSelfTests` (in `selftest.ps1`). The expected top-level function
set is therefore 219 names: the 217 existing names below plus those two.

| Module | Count | Functions |
| --- | --- | --- |
| `scripts/queue-runner.ps1` (entry point) | 1 | `Invoke-QueueRunnerMain` |
| `queue-store.ps1` | 40 | `Assert-QueueNumber`, `Get-TaskLane`, `Get-TaskBranchError`, `Get-UtcNow`, `Get-LogTimestamp`, `Format-LogLine`, `Format-TaskBoundary`, `Write-Stamped`, `Ensure-QueueDirectory`, `Get-LogDirectory`, `Ensure-LogDirectory`, `Get-SafeTaskLogId`, `Start-TaskLog`, `Write-RunnerLog`, `Write-TaskBoundary`, `Remove-CredentialText`, `Read-Queue`, `Get-TaskDependencyIds`, `Find-DependencyCycle`, `Get-NormalizedTaskOrder`, `Save-Queue`, `Get-Tasks`, `Find-Task`, `Add-QueueTaskRecord`, `Get-TaskTouches`, `Test-PathPrefixOverlap`, `Test-TouchesDisjoint`, `Test-TaskRunnable`, `Get-MaxAttempts`, `Get-TaskTimeout`, `Get-StageTimeout`, `Get-CheckWaitMinutes`, `Get-ConflictRepairAttempts`, `Get-LeaseMinutes`, `ConvertTo-UtcDateTime`, `Get-ClaudePath`, `Enter-QueueLock`, `Get-TaskAttemptLogPath`, `Get-TriageLogPath`, `Get-RepoHeadAndStatus` |
| `task-state.ps1` | 24 | `Get-ArchitectBlockReason`, `Format-ArchitectBlockReason`, `Get-TaskDisplayState`, `Get-TaskStatusColor`, `Get-ReviewFixActor`, `Get-EventLogFields`, `Add-TaskProgressEvent`, `Set-TaskCheckpoint`, `Set-TaskBlocked`, `Set-TaskDone`, `Clear-FailureFields`, `Add-DeliveryProgress`, `Get-MeaningfulError`, `Get-TaskBranchTip`, `Get-CiFailureExcerpt`, `Get-NormalizedFailureLine`, `Get-CiFailureFingerprint`, `Add-ChecksFailedProgress`, `Get-DeliveryFailureInfo`, `Get-IdenticalDeliveryBlock`, `Test-SensitivePath`, `Test-NegatedPrefix`, `Get-SensitiveDeliverableReason`, `Set-TaskFailure` |
| `claude-invoke.ps1` | 9 | `Write-ProcessOutput`, `New-FlexJobObject`, `Add-ProcessToFlexJobObject`, `Invoke-LanePreflightSweep`, `ConvertFrom-ClaudeOutput`, `Get-UsageNumber`, `Add-ClaudeUsage`, `Format-UsageTotal`, `Invoke-Claude` |
| `lane-loop.ps1` | 13 | `Get-LaneStopPath`, `Get-GracefulStopDecision`, `Sync-LocalSettings`, `Use-LaneWorktree`, `Reset-StaleClaims`, `Block-Exhausted`, `Get-RunnableTask`, `Get-StealableTask`, `Get-RunnerReloadDecision`, `Test-RunnerScriptChanged`, `Sync-PrimaryMain`, `Sync-LaneEnvironment`, `Get-RunnerScriptHash` (new) |
| `delivery.ps1` | 47 | `Get-CheckVerdict`, `Test-RustLineInCfgTestModule`, `Get-CodeQlAlertLocationClass`, `Find-CodeQlCheck`, `Get-CodeQlOnlyFailure`, `Get-CodeQlDismissalDecision`, `Get-CodeQlAlertDismissUrl`, `Invoke-CodeQlAlertDismissal`, `Wait-ForCodeQlCheckRestart`, `Get-MissingCheckContexts`, `Get-RequiredCheckContexts`, `Get-ReportedCheckNames`, `Get-MissingRequiredChecks`, `Wait-ForCheckRegistration`, `Get-MergeConflictState`, `Resolve-MergeConflictState`, `Test-PrConflicting`, `Get-ConflictMergeRef`, `Get-ConflictPathsFromMergeTree`, `Get-ConflictingPaths`, `Get-BranchCommitSubjects`, `Get-MissingReplaySubjects`, `Get-RepairReplayPlan`, `Get-KnownReplayFailure`, `Get-CombinedReplayFixRefusal`, `Invoke-ArchitectConflictRepair`, `Invoke-ConflictRepairCycle`, `Get-CommitRewriteKey`, `Get-CommitSubject`, `Get-UpstreamEquivalentCommits`, `Get-DeliveryPushState`, `Invoke-PlainDeliveryPush`, `Push-BranchWithLease`, `Invoke-AmendedTipReplay`, `Sync-DeliveryBranch`, `Test-BranchBehindBase`, `Get-StaleBaseRefreshDecision`, `Invoke-StaleBaseRefresh`, `Invoke-ArchitectPrFollowUp`, `Wait-ForChecks`, `Test-EarlyPrSubmit`, `Invoke-EarlyPrSubmit`, `Test-FixtureFreezeForTask`, `Test-ReviewerTreeUnchanged`, `Set-TaskGuardBlock`, `Test-DeliveryGuard`, `Invoke-Delivery` |
| `triage.ps1` | 34 | `Get-TriageFixRefusal`, `Test-SubstantiveMarker`, `Get-ArchitectRepairFingerprints`, `Get-ToolingRepairRefusal`, `Get-ToolingFixSlug`, `New-ToolingFixTask`, `Test-ToolingFixDiff`, `Test-PendingArchitectRepair`, `Get-ArchitectBriefKind`, `Get-ArchitectRepairRefusal`, `Invoke-ArchitectRepairRoute`, `Get-TriageGatePlan`, `Format-TriageFixRefusalDetail`, `Invoke-TriageFixGate`, `Get-JsonObjectFromText`, `Get-JsonObjectsFromText`, `ConvertFrom-TriageVerdict`, `ConvertFrom-PrFollowUpVerdict`, `Get-PrFollowUpDeliveryStop`, `Add-AttemptLogLine`, `Add-TriageOutputToLog`, `Invoke-TriageFixVerdict`, `Invoke-TriageVerdict`, `Register-InvalidTriageVerdict`, `Invoke-TriageTask`, `Get-TriageCandidates`, `Invoke-TriageForTask`, `Invoke-TriageCycle`, `Test-LastProgressTriage`, `Test-TaskNeedsTriage`, `Get-TriageRetryCount`, `Get-ConsecutiveInvalidTriageCount`, `Get-ArchitectRepairCount`, `Get-ToolingRepairCount` |
| `briefs.ps1` | 13 | `Build-ArchitectRepairBrief`, `Build-ArchitectBrief`, `Build-ArchitectConflictRepairBrief`, `Test-ArchitectConflictRepairBrief`, `Build-ArchitectPrFollowUpBrief`, `Get-BaseDeniedTools`, `Get-ConflictRepairDeniedTools`, `Get-PrFollowUpDeniedTools`, `Build-ArchitectRecoveryBrief`, `Get-ArchitectContext`, `Get-TaskCompact`, `Get-TriageTimeline`, `Get-LastCiConclusion` |
| `progress.ps1` | 28 | `Write-Tail`, `Format-TimeSpan`, `Get-TaskProgress`, `Get-ProgressTime`, `Get-FirstProgressIndex`, `Get-LastProgressIndex`, `Get-ProgressInterval`, `Get-PrCommitHash`, `Get-TaskSamplesFlag`, `Get-AttemptSummary`, `Test-ProgressCheckWaitDetail`, `Test-ProgressRemediationEvent`, `Get-ProgressFailingContexts`, `Test-ProgressAllContextsRetired`, `Get-ProgressDetailPrNumber`, `Find-ProgressRecovery`, `Get-ProgressDeliveryClassification`, `Format-ChecksClassification`, `Get-ChecksSummaryText`, `Write-ChecksSummary`, `Write-CompletionSummary`, `Write-ProgressReport`, `Get-DependencyOrder`, `Test-TransitivelyDepends`, `Get-DiagramLaneOrder`, `Get-DiagramLaneCell`, `Get-DiagramLines`, `Write-StatusDiagram` |
| `selftest.ps1` | 10 | `Invoke-CheckWaitSelfTests`, `Invoke-RebalanceSelfTests`, `Invoke-LaneWorktreeSelfTests`, `Invoke-RepairSelfTests`, `Invoke-ToolingSelfTests`, `Invoke-GracefulStopSelfTests`, `Invoke-ProcessReapSelfTests`, `Invoke-TriageSelfTests`, `Invoke-FixtureFreezeSelfTests`, `Invoke-SplitSelfTests` (new) |

Counts: 40 + 24 + 9 + 13 + 47 + 34 + 13 + 28 + 10 = 218 submodule functions,
plus 1 entry-point function = 219. The 217 existing functions are the 218
submodule functions above minus `Get-RunnerScriptHash` and
`Invoke-SplitSelfTests` (216), plus `Invoke-QueueRunnerMain` (1).

## Dot-source contract

- `scripts/queue-control.ps1`, `scripts/queue-proposer.ps1`,
  `scripts/queue-feeder.ps1`, and `scripts/audit.ps1` keep their existing
  `. (Join-Path $PSScriptRoot 'queue-runner.ps1')` line; do not edit them.
- Dot-sourcing `scripts/queue-runner.ps1` must define all 219 functions in the
  caller's scope and must not run `Invoke-QueueRunnerMain` (the final guard
  checks `$MyInvocation.InvocationName -ne '.'`).
- Their self-tests/smoke checks must pass: `queue-control.ps1 -SelfTest`,
  `queue-proposer.ps1 -SelfTest`, `queue-feeder.ps1 -SelfTest`, and
  `audit.ps1 -Kind memory -WhatIf`.

## Reload contract

- `Test-RunnerScriptChanged([string[]]$Paths)` returns `$true` when any path,
  trimmed and with `\` normalized to `/`, matches
  `^scripts/queue-runner\.ps1$`, `^scripts/queue-runner/.*\.ps1$`, or
  `^scripts/harness-invocation\.ps1$`; otherwise `$false`. Keep the existing
  cases.
- New `Get-RunnerScriptHash` in `lane-loop.ps1`:
  `param([string]$ScriptRoot = $script:ScriptRoot, [string]$EntryPath = $script:RunnerScriptPath)`.
  It enumerates the entry script, `Join-Path $ScriptRoot 'harness-invocation.ps1'`,
  and every `*.ps1` file directly under `Join-Path $ScriptRoot 'queue-runner'`,
  sorted ordinal by normalized relative path (`scripts/queue-runner.ps1` first,
  then `scripts/harness-invocation.ps1`, then
  `scripts/queue-runner/<name>.ps1`). For each file it computes the SHA256 hex
  of the file bytes and builds a line `<normalized-relative-path>:<hash>`; the
  lines are joined with `\n` and the function returns the SHA256 hex of the
  UTF-8 bytes of that string. It throws if the entry script, the harness helper,
  or the submodule directory is missing. The result is deterministic and covers
  the entry point, the shared harness helper, and every submodule.
- The entry point sets `$script:RunnerScriptHash = Get-RunnerScriptHash` after
  dot-sourcing the submodules.
- `Sync-LaneEnvironment` recomputes `$after = Get-RunnerScriptHash` (not just
  the entry file) so a submodule or harness-helper change triggers a reload.
  `Get-RunnerReloadDecision` is unchanged. `Sync-PrimaryMain` fast-forwards the
  primary checkout's `main` branch to `origin/main` when clean and on `main`,
  or fast-forwards the local `main` ref without touching the working tree when
  the primary is on another branch; a dirty primary on `main`, local commits
  ahead of origin, or a failed fetch leaves `main` as it is.
- Self-test cases: the five existing `runner-script-reload` cases stay; add
  `scripts/queue-runner/delivery.ps1` → true,
  `scripts\queue-runner\delivery.ps1` → true, a mixed list containing a
  submodule → true, `scripts/queue-runner/readme.txt` → false,
  `scripts/queue-runner-other/x.ps1` → false, `scripts/other.ps1` → false, and
  `scripts/harness-invocation.ps1` → true.
  Add `Get-RunnerScriptHash` cases: returns 64 hex characters; a temp copy of
  the entry point, harness helper, and submodules changes hash when a submodule
  or the harness helper is modified and when a submodule is added or removed.
  Add `Sync-PrimaryMain` cases (clean update, dirty skip, other-branch local
  ref update, local commits ahead) and `Sync-LaneEnvironment` cases (settings
  refresh, reload on a changed script, restart on a dirty primary without
  advancing the loaded hash, reload once the primary is clean).

## Self-tests and analyzer

- All nine existing `-SelfTest*` switches pass unchanged:
  `-SelfTestCheckWait`, `-SelfTestRebalance`, `-SelfTestLaneWorktree`,
  `-SelfTestRepair`, `-SelfTestTooling`, `-SelfTestTriage`,
  `-SelfTestGracefulStop`, `-SelfTestProcessReap`, `-SelfTestFixtureFreeze`.
- The new `-SelfTestSplit` passes.
- `queue-control.ps1 -SelfTest`, `queue-proposer.ps1 -SelfTest`,
  `queue-feeder.ps1 -SelfTest`, `check-fixture-freeze.ps1 -SelfTest`,
  `pr-state.ps1 -SelfTest`, and `test.ps1 -SelfTestJobTimeout` pass.
- `audit.ps1 -Kind memory -WhatIf` exits 0.
- PSScriptAnalyzer is clean under the existing settings:
  `Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1`
  returns no findings. Do not edit `scripts/PSScriptAnalyzerSettings.psd1`; fix
  any new finding in the split code.
- The shared runner `scripts/run-script-selftests.ps1` parses the entry point's
  param block for `-SelfTest*` switches and runs every one it finds, so
  `-SelfTestSplit` runs automatically without editing `.github/workflows/ci.yml`.
  Its required list names all ten switches, including `-SelfTestSplit`.

## Structural verification: `-SelfTestSplit`

`Invoke-SplitSelfTests` lives in `selftest.ps1`; `Invoke-QueueRunnerMain`
dispatches `-SelfTestSplit` to it. Each case prints `PASS <case>`; a failure
throws `FAIL <case>: <detail>`. The check is hermetic (no network, no build, no
repository mutation); any temp directory is under `%TEMP%` and removed in a
`finally`. Any child `pwsh` is bounded with a deadline and killed/reaped on
expiry.

| Case | Assertion |
| --- | --- |
| `split-function-coverage` | Parse the entry point and every `scripts/queue-runner/*.ps1` with `[System.Management.Automation.Language.Parser]::ParseFile`; collect top-level function definitions (`$ast.EndBlock.Statements` filtered to `FunctionDefinitionAst`). The multiset equals the expected 219 names (the 217 existing names in the mapping table plus `Get-RunnerScriptHash` and `Invoke-SplitSelfTests`), each defined exactly once. `Invoke-QueueRunnerMain` is defined in the entry point only. Every submodule defines at least one function. No unexpected top-level function names. |
| `split-submodule-purity` | For every `scripts/queue-runner/*.ps1`: `$ast.ParamBlock`, `$ast.BeginBlock`, `$ast.ProcessBlock`, and `$ast.DynamicParamBlock` are `$null`; every statement in `$ast.EndBlock.Statements` is a `FunctionDefinitionAst`; no top-level executable statements. Comments are allowed. |
| `split-entrypoint-contract` | The entry point has the comment-based help (leading `<# ... #>` with `.SYNOPSIS`), `[CmdletBinding()]`, the 21-parameter param block listed above, `#requires -Version 7`, `$ErrorActionPreference = 'Stop'`, the git env cleanup names, the dot-source of `harness-invocation.ps1`, `$script:ScriptRoot`, `$RepoRoot`, `$script:PrimaryRoot`, `$script:RunnerScriptPath`, `$script:RunnerScriptHash`, `$QueuePath`, `$script:QueueNumberSet`, a dot-source of every submodule file exactly once, the `Invoke-QueueRunnerMain` definition, and the final `if ($MyInvocation.InvocationName -ne '.') { Invoke-QueueRunnerMain }` guard. |
| `split-dot-source-contract` | A child `pwsh -NoProfile -NonInteractive` dot-sources `scripts/queue-runner.ps1` and asserts all 219 expected functions are available via `Get-Command -Name <name> -CommandType Function`; the child exits 0 and `Invoke-QueueRunnerMain` did not run (the child prints a sentinel after dot-sourcing; no queue file is created or modified). Also assert `queue-control.ps1`, `queue-proposer.ps1`, `queue-feeder.ps1`, and `audit.ps1` each contain a dot-source of `queue-runner.ps1`. |
| `split-reload-coverage` | `Test-RunnerScriptChanged` returns true for `scripts/queue-runner.ps1`, `scripts/queue-runner/delivery.ps1`, `scripts\queue-runner\delivery.ps1`, and `scripts/harness-invocation.ps1`, and false for `scripts/other.ps1`, `scripts/queue-runner/readme.txt`, `scripts/queue-runner-other/x.ps1`, `docs/x.md`, and an empty list. `Get-RunnerScriptHash` returns 64 hex characters; on a temp copy of the entry point, harness helper, and submodules the hash changes when a submodule or the harness helper is modified and when a submodule is added or removed. |
| `split-selftest-switches` | The entry point param block declares the nine existing `-SelfTest*` switches plus `-SelfTestSplit` (ten total), and `Invoke-QueueRunnerMain` dispatches each to its `Invoke-*SelfTests` function. |

## Documentation updates

- `docs/developer/queue-lanes.md`:
  - In "Commands" / "Runner", describe the new layout: `scripts/queue-runner.ps1`
    is the entry point (help, param block, state setup, dot-sources,
    `Invoke-QueueRunnerMain`, guard); the nine submodules under
    `scripts/queue-runner/` and their responsibilities; the dot-source contract
    for `queue-control.ps1`, `queue-proposer.ps1`, `queue-feeder.ps1`, and
    `audit.ps1`; the reload coverage (`Test-RunnerScriptChanged` matches
    `scripts/queue-runner.ps1` and `scripts/queue-runner/*.ps1`;
    `$script:RunnerScriptHash` covers the entry point plus all submodules); the
    new `-SelfTestSplit` switch; and the operator note that lane runners are
    persistent shells and must be restarted after merge.
  - In "Script self-tests", mention `-SelfTestSplit` and that the CI job
    discovers every `-SelfTest*` switch from the entry point's param block.
  - In the reload paragraph (around line 1046), change "changed
    `scripts/queue-runner.ps1`" to "changed `scripts/queue-runner.ps1` or any
    `scripts/queue-runner/*.ps1` submodule".
- `docs/developer/ai-assisted-development.md`:
  - §10.2 commands: add `.\scripts\queue-runner.ps1 -SelfTestSplit`.
  - §10.3 source-of-truth map: update the "Claims, lanes, delivery, merge" row
    to point at `scripts/queue-runner.ps1` (entry point) plus
    `scripts/queue-runner/` submodules and mention `-SelfTestSplit`.
  - Mention the entry-point/submodule layout in the runner commands section.
- Do not edit `docs/developer/queue-progress.md` or unrelated sections.

## Acceptance

From the repository root in PowerShell 7:

```powershell
.\scripts\queue-runner.ps1 -SelfTestCheckWait
.\scripts\queue-runner.ps1 -SelfTestRebalance
.\scripts\queue-runner.ps1 -SelfTestLaneWorktree
.\scripts\queue-runner.ps1 -SelfTestRepair
.\scripts\queue-runner.ps1 -SelfTestTooling
.\scripts\queue-runner.ps1 -SelfTestTriage
.\scripts\queue-runner.ps1 -SelfTestGracefulStop
.\scripts\queue-runner.ps1 -SelfTestProcessReap
.\scripts\queue-runner.ps1 -SelfTestFixtureFreeze
.\scripts\queue-runner.ps1 -SelfTestSplit
.\scripts\queue-control.ps1 -SelfTest
.\scripts\queue-proposer.ps1 -SelfTest
.\scripts\queue-feeder.ps1 -SelfTest
.\scripts\check-fixture-freeze.ps1 -SelfTest
.\scripts\pr-state.ps1 -SelfTest
.\scripts\test.ps1 -SelfTestJobTimeout
.\scripts\audit.ps1 -Kind memory -WhatIf
Invoke-ScriptAnalyzer -Path scripts -Recurse -Severity Error,Warning -Settings scripts/PSScriptAnalyzerSettings.psd1
.\scripts\gate.ps1
```

All must be green. `git diff --stat` must show only
`scripts/queue-runner.ps1`, `scripts/queue-runner/*.ps1`,
`docs/developer/queue-lanes.md`, `docs/developer/ai-assisted-development.md`, and this spec.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, no `PENDING_REPLAY`
  entry, no baseline JSON, and no `docs/archive/deferred.md` change: there is no
  captured ODBC behavior in this task.
- Classification: not applicable to tooling. Every check is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green after
  implementation. No SQL Server capture, no baseline JSON, no deviation entry.
- Regression is frozen by the acceptance commands and `-SelfTestSplit`.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `split-function-coverage` | host-only tooling | spec only; `-SelfTestSplit` not yet implemented | **green** |
| `split-submodule-purity` | host-only tooling | spec only; submodules absent | **green** |
| `split-entrypoint-contract` | host-only tooling | spec only; entry point not split | **green** |
| `split-dot-source-contract` | host-only tooling | spec only; submodules absent | **green** |
| `split-reload-coverage` | host-only tooling | spec only; submodule paths not recognized | **green** |
| `split-selftest-switches` | host-only tooling | spec only; `-SelfTestSplit` absent | **green** |

## Conflicts / pending

- **Roadmap section absent.** `docs/archive/roadmap.md` in this worktree has no Phase
  11 section (the phase table ends at Phase 5 and the ledger at Phase 9); the
  task record in `.local/queue/tasks.json` and the architect brief are the
  authority. No roadmap edit is in scope.
- **Line/function count in the task record.** The task record says "8,347 lines
  with 210 functions"; the actual file at `origin/main` `b5e14726` is 9,321
  lines with 216 top-level `^function ` definitions. The spec uses the verified
  9,321 / 216.
- **Tenth self-test switch.** The brief says "all 9 `-SelfTest*` switches"; the
  spec adds a tenth, `-SelfTestSplit`, per the structural-verification
  requirement. The CI job's required list in `.github/workflows/ci.yml` still
  names the original nine; its discovery loop parses the param block and runs
  every `-SelfTest*` switch, so `-SelfTestSplit` runs without editing `ci.yml`.
  Adding it to the required list is a separate `ci.yml` change outside this
  task's touches.
- **Analyzer settings outside touches.** `scripts/PSScriptAnalyzerSettings.psd1`
  is outside the task touches; the split must be analyzer-clean under the
  existing settings. If a new finding appears, fix the code rather than adding
  an exclusion.
- **`audit.ps1` has no `-SelfTest`.** Its dot-source smoke check is
  `.\scripts\audit.ps1 -Kind memory -WhatIf` (as in
  `docs/developer/ai-assisted-development.md` §10.3).
- **`queue-feeder.ps1 -SelfTest`.** The brief's item 7 list omits it, but item
  5 requires the dot-sourcing scripts' self-tests to pass; it is included in
  the acceptance commands.
- **Persistent lane runners.** Lane runners are persistent shells; the operator
  restarts them after merge. The reload path covers submodule changes, but a
  running lane still needs the operator restart to load the new layout the
  first time (the old runner only hashes the entry script and only recognizes
  `scripts/queue-runner.ps1`). Document this in `docs/developer/queue-lanes.md`.
- **Frozen new function names.** `Get-RunnerScriptHash` and
  `Invoke-SplitSelfTests` are new functions in the expected 218-name set. If
  the coder implements the hash inline or names the self-test function
  differently, the spec's expected set must be revised through the architect
  (fixture revision).
- **Hash ordering.** `$script:RunnerScriptHash` is computed after dot-sourcing
  the submodules because `Get-RunnerScriptHash` lives in `lane-loop.ps1`; this
  is an ordering change from the current line 344 but not a behavior change.
  The structural check asserts the hash line follows the dot-sources.
- **Only allowed body change.** `Test-FixtureFreezeForTask` is the only existing
  function body that changes (`$PSScriptRoot` → `$script:ScriptRoot`). Any other
  body change is a spec violation.
- **Bounded child process.** The `split-dot-source-contract` case spawns a
  child `pwsh`; it must bound the wait with a deadline and kill/reap the child
  on expiry, and remove its temp directory in a `finally`.
- No ODBC reference or capture conflict applies; this is a tooling contract.
