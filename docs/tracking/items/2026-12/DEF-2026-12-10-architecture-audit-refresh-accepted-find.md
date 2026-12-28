---
id: DEF-2026-12-10-architecture-audit-refresh-accepted-find
kind: def
state: resolved
status_text: resolved
title: Architecture audit refresh accepted findings need fix PRs
date: 2026-12-10
track: docs
order: 159
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while running `7-architecture-audit-refresh` (Phase 7)
- Observed: the refreshed audit against `origin/main` @ `d6904bb` accepted five
  findings; each needs its own reviewable PR and none changes behavior in this
  task. Full evidence, smallest fix, and scope are in
  `docs/architecture/agreed-findings.md`.
  - F7 (medium): the host-side OAuth2 token POST runs synchronously on the
    application thread, a DBC cancel cannot reach the pre-frame window, and
    `WinHttpSetTimeouts` applies four per-phase bounds rather than one deadline
    (ADR 0009 decisions 6 and 11; phase-8 refresh spec). Resolved by PR #402
    (`fix/oauth2-cancel-deadline` scope): the acquisition carries the DBC
    host-work cancel window, the WinHTTP exchange aborts on cancel or one
    `OAuth2HttpTimeoutMs` whole-request deadline, and a cancel synthesizes
    `HY008` on the original operation with no `refresh_auth` frame and no
    retry.
  - F8 (low): process-global `TokenCache` entries/flights and
    `DiscoveryCache.entries` grow without eviction while the persistent tier
    caps at 64. Resolved by PR #403 (`feat/oauth-cache-bound` scope): both
    `TokenCache.entries` and `DiscoveryCache.entries` cap at the persistent
    store's `MAX_ENTRIES` (64), evicting the stalest entry, and
    `TokenCache::flight` prunes idle flight locks, each bound covered by a
    unit test.
  - F9 (low): the module-wide `allow(dead_code)` in `sdk/src/oauth/mod.rs`
    hid the uncalled `OAuth2Config::is_confidential`. Resolved by PR #405 and
    closed out in #423: the blanket attribute is gone,
    `OAuth2Config::is_confidential` is deleted, and `TokenCache::new` is
    cfg-gated to its two real seams (`not(windows)` and `test`) instead of
    relying on a suppression. No behavior, wire, or baseline change.
  - F10 (low): `scripts/test-dm.ps1` `SetupSmoke` leaks
    `HKCU:\SOFTWARE\ODBC\ODBC.INI` and duplicates the lifecycle
    provision/cleanup path. Resolved by PR #399: `New-DmProvisioning`/
    `Remove-DmProvisioning` are the one tracked path for both functions, and
    cleanup removes `$IniRoot` and every parent the run created. This branch
    (`fix/test-dm-registry-leak`) adds the automated, unprivileged `-SelfTest`
    of that HKCU path
    (`docs/test-specs/phase-6/test-dm-provisioning-selftest.md`).
  - F11 (low): `.github/workflows/ci.yml` copies the stage block into two jobs
    and the cross-implementation step into three. Resolved in this branch
    (`fix/ci-stage-dedup`): the stage block is the one composite action
    `.github/actions/stage-binaries` (landed by #400), and the
    cross-implementation step is the one composite action
    `.github/actions/sample-conformance`, used by the three sample jobs. The
    sample jobs stay literal, not a matrix: #419 reverted the matrix because a
    job skipped through `needs` never expands, so the required `Rust sample`,
    `C# sample`, and `Java sample` contexts would never report. Job names,
    required-check contexts, and commands are unchanged.
- Expected: one PR per finding through the normal roles; no rewrite.
- Needed: nothing; all five fix PRs and this closeout doc pass landed.
