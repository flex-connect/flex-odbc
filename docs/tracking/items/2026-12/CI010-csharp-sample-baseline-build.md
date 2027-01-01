---
id: CI010-csharp-sample-baseline-build
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI6, PR #1188)
title: samples_csharp builds tools/sqlserver-baseline, unreferenced by sample tests
date: 2026-12-31
track: ci
priority: low
effort: S
rationale: samples_csharp builds tools/sqlserver-baseline, unreferenced by sample tests
evidence: `.github/workflows/ci.yml:1227-1228` builds `tools/sqlserver-baseline/SqlServerBaseline.csproj` in `samples_csharp`; no file under `samples/csharp-sample` references the tool; step duration 4 s
action: Remove the step, or document why the compile check belongs there
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: Dead build step in the sample job.
- Expected: samples_csharp builds only what the sample tests use.
- Needed: Remove the step, or document why the compile check belongs there.
- Task: CI6
- PR: #1188
- Resolved (2026-12-31, task CI6): removed the dead `samples_csharp` `tools/sqlserver-baseline` build step; gate self-test `ci-samples-csharp-no-baseline-build`.
