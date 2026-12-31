---
id: CI2
kind: issue
state: resolved
status_text: resolved (2026-12-31, task CI1)
title: Unit tests waits on Build (debug) only for a 9 s parity step
date: 2026-12-31
track: ci
priority: high
effort: S
rationale: Unit tests waits on Build (debug) only for a 9 s parity step
evidence: `.github/workflows/ci.yml:580` (`needs: build_debug`), `:591-595` (downloads debug binaries), `:741-744` (`Perf DLL transport parity` uses `FLEX_ODBC_DLL` from the artifact); run history: Build (debug) 137-209 s, Unit tests starts 166-230 s after run start and finishes last in every sampled run
action: Drop `needs: build_debug` from Unit tests, remove the debug-binary download, and move `Perf DLL transport parity` to ABI tests or the perf job
source: docs/ci/agreed-findings.md
updated: 2026-12-31
---

- Function: ci
- Found by: CI audit 2026-12-31 (`docs/ci/agreed-findings.md`).
- Observed: The critical job waits ~3 min for an artifact it uses for one 9 s step.
- Expected: Unit tests starts after change detection and the parity step runs in a job that already stages `flex_odbc_test.dll`.
- Needed: Drop `needs: build_debug` from Unit tests, remove the debug-binary download, and move `Perf DLL transport parity` to ABI tests or the perf job.
- Resolved (2026-12-31, task CI1): `unit_test` needs `changes`, drops the debug-binary download, and `Perf DLL transport parity` runs in `abi_test` against `artifacts\flex_odbc_test.dll`.
