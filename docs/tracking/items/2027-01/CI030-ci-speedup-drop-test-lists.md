---
id: CI030-ci-speedup-drop-test-lists
kind: issue
state: resolved
status_text: resolved (2027-01-02, PR #1245)
title: CI speedup: drop maintained test target lists in favor of one wave plus serial retry
date: 2027-01-02
track: ci
priority: medium
effort: S
rationale: `scripts/run-test-binaries.ps1` (CI028, PR #1242) required maintaining `$script:SerialTailTargets`, `$script:SlowFirstTargets`, and `$script:AuthCacheRootTargets` for a two-wave schedule, which duplicated test knowledge and could silently drift from the workspace; only listed auth/oauth targets got isolated OAuth cache roots.
evidence: `scripts/run-test-binaries.ps1`, `scripts/gate.ps1`, `scripts/test.ps1`, `.github/workflows/ci.yml`, `DEVELOPMENT.md`, `BUILD.md`, `sdk/src/oauth/protected_store.rs`, `sdk/src/platform/token_store.rs`, `sdk/abi-tests/tests/launch.rs`, `test-harness/tests/auth_wire.rs`, `docs/tracking/items/2027-01/CI028-ci-speedup-step3.md`.
action: remove the three target lists, `-SerialTail`, selection and validation helpers, and the two-wave split; run every discovered binary in one throttle-3 wave ordered by package then target (ordinal); give every job its own temporary `FLEX_ODBC_OAUTH_CACHE_ROOT` that overrides explicit env; retry failed binaries once serially (throttle 1) with fresh logs and cache root while leaving exit 124 (timeout) unretried; update gate assertions, runner self-tests, docs, comments, and test seams.
source: operator note (2027-01-02)
updated: 2027-01-02
---

- Function: ci
- Found by: operator, reviewing CI speedup follow-ups after CI028 (PR #1242)
- Observed: `scripts/run-test-binaries.ps1` maintained `$script:SerialTailTargets`, `$script:SlowFirstTargets`, and `$script:AuthCacheRootTargets` to split jobs into a parallel wave and a serial tail, gave isolated OAuth cache roots only to listed auth/oauth binaries, and carried dead parameters (`-SerialTail`, `-Target` on `Get-BinaryJobEnvironment`, `$allowSubset`, `$schedule`).
- Expected: every discovered test binary runs in one wave with default `-Throttle 3`, ordered deterministically by package then target (ordinal); every job gets its own existing temporary `FLEX_ODBC_OAUTH_CACHE_ROOT` that overrides explicit `-Env`/`-PackageEnv` values; each failed binary except timeouts is retried once serially (throttle 1) with a fresh job, distinct logs, and fresh cache root; timeout exit 124 is reported as a failure without retry; final failures are computed after the merge and reported once; no maintained target lists remain in the runner or gate assertions.
- Needed: remove the three lists and the selection/auth validation helpers; inject the cache root in `New-BinaryJob`/`Get-BinaryJobEnvironment` and guard an empty or relative `-OAuthCacheRoot`; add serial retry pass/fail logging (`PASS (serial retry)` with first-attempt log, `FAIL (retry, exit N)` with both logs); rewrite runner self-tests and `scripts/gate.ps1` `test-runner-wiring` assertions; update comments and docs; preserve coverage in `sdk/abi-tests/tests/launch.rs` and `test-harness/tests/auth_wire.rs` under runner-assigned cache roots.
- Resolved (2027-01-02): `scripts/run-test-binaries.ps1` drops all three target lists, `-SerialTail`, `Select-SerialTailBinaries`, `Assert-AuthCacheRootTargets`, `Get-OrderedParallelBinaries`, and the two-wave split; it sorts binaries by package then target (ordinal), gives every `New-BinaryJob` a unique existing temporary `FLEX_ODBC_OAUTH_CACHE_ROOT` overriding explicit env, and retries each failed non-124 binary once serially via a fresh `New-BinaryJob` with `LogBase` derived from `<base>--retry` (with a `-N` suffix on collision); retry pass replaces the entry with `Retried=$true`, `FirstExitCode`, `FirstLog`, and prints `PASS (serial retry)`, while retry failure keeps both logs and prints `FAIL (retry, exit N)`. Runner self-tests and gate negative/positive assertions cover the removed lists, per-binary root injection, retry behavior, ordering, log-base validation/collisions, and timeout handling; `launch.rs` clears `FLEX_ODBC_OAUTH_CACHE_ROOT` for its fresh-`LOCALAPPDATA` assertion, `auth_wire.rs` restores the prior value on drop, and `protected_store.rs`/`token_store.rs` test roots save and restore the prior cache root instead of removing it; CI, `test.ps1`, `DEVELOPMENT.md`, and `BUILD.md` comments match the single-wave-plus-retry design. Follow-up to CI028 (PR #1242).
- PR: #1245
