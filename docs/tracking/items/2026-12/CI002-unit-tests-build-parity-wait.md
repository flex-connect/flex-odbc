---
id: CI002-unit-tests-build-parity-wait
kind: issue
state: wontfix
status_text: resolved (2026-12-31, won't-do, PR #1187)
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
- Task: CI1
- PR: #1187
- Resolved (2026-12-31, won't-do): `build_debug` is the only saver of the debug target cache (`cargo-debug-<Cargo.lock hash>`); a `needs: changes` job can start before that cache is saved and rebuild from scratch. The wait buys the warm cache and the debug artifact, not only the 9 s parity step. `unit_test` keeps `needs: build_debug`, the debug-binary download, and `Perf DLL transport parity`.
