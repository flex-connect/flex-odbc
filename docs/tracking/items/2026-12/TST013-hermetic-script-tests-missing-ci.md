---
id: TST013-hermetic-script-tests-missing-ci
kind: issue
state: resolved
status_text: resolved (2026-12-30, task Q13, PR #1171)
title: Hermetic script self-tests are not in the CI self-test list
date: 2026-12-27
track: testing
priority: low
effort: L
rationale: Hermetic script self-tests are not in the CI self-test list
evidence: `.github/workflows/ci.yml`, `scripts/*.ps1`
action: Add the hermetic self-tests to the CI list or document why they are local-only.
source: docs/testing/agreed-findings.md
plan: PT-21, PT-30
updated: 2026-12-31
---

- **Evidence.** `.github/workflows/ci.yml:164-189` (selected self-test list);
  hermetic switches not in that list: `scripts/build-sdk.ps1:55`,
  `scripts/dm-provisioning.ps1:596`, `scripts/test-dm.ps1:69`,
  `scripts/sample-conformance.ps1:38`, and the check guards' self-tests.
- **Claim vs proof.** The self-tests claim to cover the scripts; several
  hermetic `-SelfTest` switches have no CI runner.
- **Problem.** A regression in those scripts' self-test logic is not caught.
- **Smallest proposed fix.** Add the hermetic self-tests to the CI list or
  document why they are local-only.
- **Scope.** One reviewable PR (`.github/workflows/ci.yml`).
- **Status.** resolved.
- PR: #1171
- Resolved (2026-12-30, task Q13): the CI Script self-tests job now runs the
  hermetic self-tests for `scripts/build-sdk.ps1`, `scripts/dm-provisioning.ps1`,
  `scripts/test-dm.ps1`, `scripts/start-sidecar.ps1`, and the check guards
  (`check-adr-grill`, `check-agent-docs`, `check-audit-deliverable`,
  `check-docs-export-surface`, `check-rs-line-budget`, `check-secrets`);
  `scripts/gate.ps1` mirrors the same list. `scripts/test-dm.ps1 -SelfTest` was
  repaired to run green on PowerShell 7.5+ (pass the key path to
  `CreateFromPemFile`, normalize `ConvertFrom-Json` timestamps back to ISO
  strings, and remove the throwaway parent key after the run-context case);
  `scripts/check-rs-line-budget.ps1` no longer coerces the `git show` line
  array to a string in `Get-LineCount`, so its `-SelfTest` passes.
  `scripts/sample-conformance.ps1 -SelfTest` stays local-only: it needs the
  built `flex-odbc-test-harness.exe` and `flex-odbc-mock-sidecar.exe`, which
  the Script self-tests job does not build; the sample-conformance jobs
  exercise the script against samples.
