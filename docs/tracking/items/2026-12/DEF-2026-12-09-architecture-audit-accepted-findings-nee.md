---
id: DEF-2026-12-09-architecture-audit-accepted-findings-nee
kind: def
state: resolved
status_text: resolved
title: Architecture audit accepted findings need fix PRs
date: 2026-12-09
track: docs
order: 180
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while running `7-code-map-evaluation` (Phase 7)
- Observed: the refreshed two-agent audit accepted five findings against
  `origin/main` @ `5b13492`; each needs its own reviewable PR and none changes
  behavior in this task. The full evidence, smallest fix, and scope are in
  `docs/architecture/agreed-findings.md`.
  - F1 (high): best-effort teardown uses `SQL_ATTR_CONNECTION_TIMEOUT` (default
    0 = no deadline), so a live-but-unresponsive sidecar can block
    `SQLFreeStmt(SQL_DROP)`, `SQLFreeHandle`, or `SQLDisconnect` forever; the
    phase-7 teardown spec (`grpc-only-slice2-deadlines.md:247-249`) must change
    with the code. Resolved by `arch-f1-teardown-deadline`
    (`feat/teardown-deadline`): notification-only frees take a fixed 1 s host
    teardown bound, while `SQLDisconnect` keeps the DBC attribute (0 may
    block).
  - F2 (medium): six truncation sites record `SQL_ERROR` instead of
    `SQL_SUCCESS_WITH_INFO`, so `SQL_DIAG_RETURNCODE` lies (a recurrence after
    resolved F14). Resolved by `arch-f2-diag-returncode`
    (`feat/diag-returncode`): `DiagSink::set_warning` records the warning return
    code at all six sites.
  - F3 (medium): a contained server handler panic maps to fatal
    `IpcError::Protocol` and shuts down the environment. Resolved by
    `arch-f3-server-panic` (`feat/server-panic`): `IpcError::Server` covers
    `Internal`/`FailedPrecondition`, reports `HY000`, and does not call
    `env.shutdown()`; fatal `Protocol` stays for version/id/shape errors.
  - F5 (low): dead pipe-era `CommandSpec::parse`/`resolve_program`. Resolved by
    `arch-f5-dead-command-spec` (`feat/platform-dead-command-spec`): both and
    their tests are deleted; `CommandSpec::parse_absolute` remains for the
    setup-provider path.
  - F6 (low): split the 32,237-line ABI test file and share its symbol loading.
    Resolved by `arch-f6-abi-split` (`feat/abi-test-split`): domain files under
    `sdk/abi-tests/tests/` share the loader in `tests/common/mod.rs`.
- Expected: one PR per accepted finding through the normal roles; no rewrite.
- Needed: nothing; all five fix PRs and the 2026-12-09 closeout docs pass
  landed.
