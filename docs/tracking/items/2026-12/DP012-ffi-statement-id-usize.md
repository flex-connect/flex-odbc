---
id: DP012-ffi-statement-id-usize
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-dp12-typed-stmt-ids, PR #1017)
title: FFI code still passes statement ids as `usize`
date: 2026-12-27
track: design-patterns
priority: low
effort: L
rationale: FFI code still passes statement ids as `usize`
evidence: `sdk/src/odbc/ffi/common.rs`, `sdk/src/odbc/ffi/catalog.rs`, `sdk/src/odbc/ffi/statement/`
action: Thread `StmtId`/`WireStmtId` through the FFI helpers and remove the blanket `From<usize>` conversion.
source: docs/design-patterns/agreed-findings.md
plan: PT-16
updated: 2026-12-28
---

- **Evidence.** `StmtCtx.stmt_id: usize` (`ffi/common.rs:99`),
  `run_catalog_request` `stmt_id: usize` (`ffi/catalog.rs:414`), and many
  `stmt_id: usize` parameters in `fetch.rs`, `exec.rs`, and `bulk.rs` (for
  example `bulk.rs:169,198,355,1378,1389,1400,1601,1613,1633`;
  `fetch.rs:713,734,1036,1259,1470,1707,1771`). `impl From<usize> for
  WireStmtId` (`handles/ids.rs:172`) lets any `usize` become a wire id.
- **Pattern / anti-pattern.** Primitive obsession at the FFI boundary.
- **Problem.** The typed `StmtId`/`WireStmtId` newtypes exist, but FFI helpers
  still pass raw `usize`, so the compiler cannot catch a mix-up between
  statement ids and other integers.
- **Smallest proposed fix.** Thread `StmtId`/`WireStmtId` through the FFI
  helpers and remove the blanket `From<usize>` conversion.
- **Scope.** One reviewable PR.
- **Status.** open. From the Grok review reconciliation (Grok 2026-12-24 L1);
  re-verified at HEAD `45489c17`.
- Resolved (2026-12-28, task refactor-dp12-typed-stmt-ids, PR #1017): typed statement ids as `StmtId` through the FFI helpers.
