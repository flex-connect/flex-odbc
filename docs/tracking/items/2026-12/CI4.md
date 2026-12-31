---
id: CI4
kind: issue
state: open
status_text: open
title: gate.ps1 never runs check-fixture-freeze.ps1
date: 2026-12-31
track: ci
priority: medium
effort: S
rationale: gate.ps1 never runs check-fixture-freeze.ps1
evidence: `scripts/gate.ps1:459,1003` run only `check-fixture-freeze.ps1 -SelfTest`; the check itself runs only in CI (`.github/workflows/ci.yml:851`, PR only) and the queue runner
action: Add `check-fixture-freeze.ps1 -PrBase` (or the branch-point equivalent) to the gate's docs checks
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: A frozen-path edit passes the local gate and fails CI.
- Expected: The local gate runs the fixture-freeze check.
- Needed: Add `check-fixture-freeze.ps1 -PrBase` (or the branch-point equivalent) to the gate's docs checks.
