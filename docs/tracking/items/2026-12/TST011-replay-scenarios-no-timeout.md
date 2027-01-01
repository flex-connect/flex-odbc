---
id: TST011-replay-scenarios-no-timeout
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q11, PR #1142)
title: `replay-scenarios.ps1` waits for a scenario with no timeout
date: 2026-12-27
track: testing
priority: low
effort: M
rationale: `replay-scenarios.ps1` waits for a scenario with no timeout
evidence: `scripts/replay-scenarios.ps1`
action: Add a bounded wait (e.g., `WaitForExit($timeoutMs)` and kill the process on timeout).
source: docs/testing/agreed-findings.md
plan: PT-30
updated: 2026-12-31
---

- **Evidence.** `scripts/replay-scenarios.ps1:120`
  (`$Run.Process.WaitForExit()` with no timeout); `Complete-Scenario`
  (`:117-134`); CI `client-simulator` job runs this script
  (`.github/workflows/ci.yml:693`).
- **Claim vs proof.** The script claims to run each scenario and report its
  exit; it waits unbounded for the process.
- **Problem.** A hung scenario hangs the CI `client-simulator` job until the
  job timeout; no per-scenario failure is reported.
- **Smallest proposed fix.** Add a bounded wait (e.g., `WaitForExit($timeoutMs)`
  and kill the process on timeout).
- **Scope.** One reviewable PR (`scripts/replay-scenarios.ps1`).
- **Status.** open.
- PR: #1142
- Resolved (2026-12-30, task Q11): `scripts/replay-scenarios.ps1` bounds each
  scenario with `-ScenarioTimeoutSeconds` (default 300 s), kills the process
  tree on expiry, records exit 124 and the timeout in the log header, and
  bounds the async pipe drains; the hermetic `-SelfTest` covers the timeout,
  process-tree kill, normal exit, and non-zero exit cases and is registered in
  `scripts/gate.ps1` and the CI Script self-tests job.
