---
id: DEF-2026-12-20-dev-bundle-test-script-no-selftest
kind: def
state: resolved
status_text: resolved (2026-12-22, dev-bundle-test-script-selftest)
title: `scripts/test-dev-bundle.ps1` has no self-test for its summary and missing-zip failure paths
date: 2026-12-20
track: tooling
order: 36
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Task: dev-bundle-test-script-selftest
- Found by: reviewer, while `dev-bundle-build`.
- Observed: `Assert-BundleSummary` and the missing-zip `-RequireRun` path in
  `scripts/test-dev-bundle.ps1` have no test exercising their failure paths;
  the phase-12 spec explicitly gives the script no `-SelfTest` because it
  needs a built zip.
- Expected: the spec's `test-dev-bundle.ps1` contract (no `-SelfTest`;
  exercised by the `Developer bundle build` CI job).
- Needed: decide whether to add a pure-output self-test via a spec revision,
  or accept the gap; the CI job covers the happy path.
