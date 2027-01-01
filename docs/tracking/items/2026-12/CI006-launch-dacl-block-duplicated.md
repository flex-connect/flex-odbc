---
id: CI006-launch-dacl-block-duplicated
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI6, PR #1188)
title: Launch-directory DACL block duplicated in two jobs
date: 2026-12-31
track: ci
priority: low
effort: S
rationale: Launch-directory DACL block duplicated in two jobs
evidence: `.github/workflows/ci.yml:625-672` (Unit tests) and `:1076-1144` (Conformance) contain the same launch-directory DACL restriction block (~50 lines each)
action: Extract to a composite action or a script under `scripts/`
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: Two copies of the ADR 0042 launch-path invariant drift independently.
- Expected: One shared implementation of the DACL restriction.
- Needed: Extract to a composite action or a script under `scripts/`.
- PR: #1188
- Resolved (2026-12-31, task CI6): extracted the launch-directory DACL block to `scripts/restrict-launch-dacl.ps1`; `unit_test`, `conformance`, and `stage-binaries` call it; gate self-test `ci-dacl-script-extracted`.
