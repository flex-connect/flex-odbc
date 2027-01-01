---
id: CI008-rust-sample-rebuilds-sidecar
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI6, PR #1188)
title: samples_rust rebuilds rust-sidecar.exe already in the debug artifact
date: 2026-12-31
track: ci
priority: low
effort: S
rationale: samples_rust rebuilds rust-sidecar.exe already in the debug artifact
evidence: Build (debug) builds `flex-odbc-rust-sample` (`.github/workflows/ci.yml:307-308`) and stages `rust-sidecar.exe` into the debug artifact (`:334`); `samples_rust` downloads that artifact (`:1162`) and rebuilds the sample (`:1194`) to place it at `target\debug\rust-sidecar.exe` (`:1200`)
action: Copy `artifacts\rust-sidecar.exe` to `target\debug\rust-sidecar.exe` instead of rebuilding
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: Redundant compile in the sample job.
- Expected: samples_rust uses the staged binary.
- Needed: Copy `artifacts\rust-sidecar.exe` to `target\debug\rust-sidecar.exe` instead of rebuilding.
- Task: CI6
- PR: #1188
- Resolved (2026-12-31, task CI6): `samples_rust` copies `artifacts\rust-sidecar.exe` to `target\debug\rust-sidecar.exe` instead of rebuilding; gate self-test `ci-samples-rust-uses-artifact`.
