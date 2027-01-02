---
id: CI031-ci-speedup-script-selftests
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1246)
title: CI speedup: parallelize script and queue-runner self-tests with a shared runner
date: 2027-01-02
track: ci
priority: medium
effort: M
rationale: The `queue_runner_selftest` (~227 s) and `scripts_selftest` (~155 s plus ~28 s PSScriptAnalyzer) CI jobs and the local gate ran independent self-tests sequentially in one process, so CI critical-path time grew with every added self-test.
evidence: `.github/workflows/ci.yml`, `scripts/run-script-selftests.ps1`, `scripts/gate.ps1`, `scripts/queue-runner.ps1`, `scripts/queue-runner/selftest.ps1`, `scripts/dm-provisioning.ps1`, `scripts/test-dm.ps1`, `scripts/replay-scenarios.ps1`, `scripts/check-fixture-freeze.ps1`, `scripts/queue-monitor.ps1`, `scripts/cleanup-local.ps1`, `scripts/check-doc-consistency.ps1`, `docs/developer/queue-commands.md`, `docs/developer/ai-assisted-development.md`, `docs/test-specs/phase-0/ci-critical-path-gate-parity.md`.
action: add shared `scripts/run-script-selftests.ps1` (throttle 3, sequential throttle 1, per-job timeout and process-tree kill, per-job logs, failure aggregation, plan JSON); run queue-runner switches (all ten including `-SelfTestSplit`) and all 31 script self-test commands plus PSScriptAnalyzer concurrently; make `gate.ps1` derive its plan from the runner and assert parity; make HKCU self-test paths unique per process and guard shared-parent deletion; reduce fixed waits and redundant git spawns; update CI, docs, frozen test specs, and gate self-tests.
source: operator note (2027-01-02), CI speedup step 4 after CI028 (PR #1242) and CI030 (PR #1245)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI speedup follow-ups after CI028 and CI030
- Observed: `scripts_selftest` ran 28 PowerShell self-tests, two python self-tests, and PSScriptAnalyzer sequentially; `queue_runner_selftest` ran the ten queue-runner switches sequentially in one pwsh process; the local gate mirrored the same sequential loop. The dm-provisioning and test-dm self-tests shared fixed HKCU test paths and both removed `HKCU:\SOFTWARE\FlexOdbcTests`, so parallel runs collided. Several self-tests paid fixed sleeps and repeated git config/rev-parse spawns.
- Expected: One shared runner is the single source of truth for the script self-test commands (31 jobs), the ten required queue-runner switches, PSScriptAnalyzer, throttle 3, per-job timeout/tree kill, per-job logs, and failure aggregation; CI and the local gate call it; the gate plan derives from the runner and a gate self-test asserts parity; HKCU self-test trees are unique per process and the shared parent is deleted only when this run created it and it is empty; waits and git spawns are reduced without cutting coverage.
- Needed: Add `scripts/run-script-selftests.ps1` with `-SelfTest` and `-Plan`; update `ci.yml` jobs to invoke it with `-QueueRunnerOnly`/`-ScriptsOnly`; update `gate.ps1` `Get-ScriptSelfTestPlan`, `Invoke-ScriptSelfTests`, and its self-tests; fix HKCU collisions; trim waits and git spawns; update docs, test specs, and record CI031.
- Resolved (2027-01-02): `scripts/run-script-selftests.ps1` runs queue-runner switches and script self-test commands (28 PowerShell + 2 python + its own `-SelfTest` = 31 commands) plus PSScriptAnalyzer as concurrent jobs with default throttle 3, `-Sequential` (throttle 1), per-job timeout and process-tree kill (exit 124), logs under `.local/script-selftest-logs/<stamp>-<PID>-<guid>`, repo-root working directory, child `ExitCode`, and aggregated failures. `-Plan` JSON supplies the command list and all ten required queue-runner switches (`-SelfTestSplit` included); `gate.ps1` derives its plan from it and asserts the runner plan against the hardcoded expected switch and command lists. `ci.yml` keeps both jobs (`queue_runner_selftest` with `-QueueRunnerOnly`, `scripts_selftest` with `-ScriptsOnly` and the PSScriptAnalyzer install step), and the runner selects PSScriptAnalyzer concurrently when installed. `dm-provisioning.ps1` and `test-dm.ps1` use unique per-process HKCU test roots and remove the shared parent only when they created it and it is empty. Queue-runner split timeout is 4 s (10 s child), replay timeout cases are 1 s (headers updated), and git identity/autocrlf come from environment with unused rev-parse calls skipped and worktree/commit shortcuts at the listed sites.
- Follow-up: remaining per-repo git config spawns are out of scope for CI031 and live in `scripts/check-risky-diff.ps1`, `scripts/queue-control.ps1`, `scripts/tracking/check.ps1`, and `scripts/gate.ps1`.
- Follow-up: the test-dm DM run path (`Invoke-PersistentLifecycle` / `Invoke-Lifecycle` in `scripts/test-dm.ps1`, around lines 1119-1205 and 1299-1407) still uses the shared `HKCU:\SOFTWARE\FlexOdbcTests\DmConfigFailure` key and removes the shared parent; that is operator-run (not parallel self-test) and is out of scope for CI031.
- PR: #1246
