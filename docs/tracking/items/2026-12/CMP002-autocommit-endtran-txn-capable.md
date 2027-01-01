---
id: CMP002-autocommit-endtran-txn-capable
kind: issue
state: resolved
status_text: resolved (2026-12-29, task c4-2-end-tran-gate)
title: autocommit, SQLEndTran, and SQL_TXN_CAPABLE disagree.
date: 2026-12-27
track: compliance
priority: high
effort: M
rationale: autocommit, SQLEndTran, and SQL_TXN_CAPABLE disagree.
evidence: `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/info.rs`, `sdk/src/odbc/ffi/connection.rs`
action: Follow the ODBC standard: default autocommit ON; ask the sidecar `SQL_TXN_CAPABLE` before/after connection and use it; autocommit mode decides `SQLEndTran` behavior (autocommit ON: no-op; manual-commit: forward commit/rollback). Agree with Grok 2026-12-24 H1 design option (1) for a sidecar that reports `SQL_TC_NONE`: autocommit-only host gate — `SQL_AUTOCOMMIT_OFF` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and keeps ON, `SQLGetConnectAttr` answers ON locally, do not forward 102. The gate is driven by the sidecar's `SQL_TXN_CAPABLE` answer, not a hardcoded autocommit-only assumption; a sidecar reporting a transaction-capable value (1–4) allows manual commit and `SQLEndTran` forwarding. ADR 0036 as written (execution bit `supports_transactions = 23`, raw 102 forwarding) does not match this decision; a follow-up task/ADR revision is needed, and the rule `.claude/rules/odbc-connect.md:100-108` and `odbc-support.md:42` are updated with that follow-up.
source: docs/compliance/agreed-findings.md
plan: PT-04
updated: 2026-12-29
---

- **Side A (code and ADR 0036).** `sdk/src/odbc/handles/connection.rs:499-573`
  forwards `EndTranRequest` when `transaction_capable()` and autocommit is not
  `On`; `sdk/src/odbc/info.rs:904-944` forwards `SQL_TXN_CAPABLE` when
  `supports_txn_capable`; `sdk/src/odbc/ffi/connection.rs:1580-1584` refuses
  autocommit OFF with `HYC00` when the sidecar lacks `supports_transactions`.
  ADR 0036 (`docs/adr/0036-end-tran-forwarding.md:3`) is **Proposed**.
- **Side B (rule and `odbc-support.md`).** `.claude/rules/odbc-connect.md:100-108`
  and `docs/developer/odbc-support.md:42` still say `SQLEndTran` is the
  autocommit-only no-op and sends nothing to the sidecar.
- **Exact question for the human.** Is ADR 0036 accepted (then update the rule
  and `odbc-support.md:42`), or is the forwarding code to be reverted until
  acceptance? (Same question as doc-code-audit D89.)
- **Decision (2026-12-27, owner).** Follow the ODBC standard: default
  autocommit ON; ask the sidecar `SQL_TXN_CAPABLE` before/after connection and
  use it; autocommit mode decides `SQLEndTran` behavior (autocommit ON: no-op;
  manual-commit: forward commit/rollback). Agree with Grok 2026-12-24 H1
  design option (1) for a sidecar that reports `SQL_TC_NONE`: autocommit-only
  host gate — `SQL_AUTOCOMMIT_OFF` returns `SQL_SUCCESS_WITH_INFO`/`01S02` and
  keeps ON, `SQLGetConnectAttr` answers ON locally, do not forward 102. The
  gate is driven by the sidecar's `SQL_TXN_CAPABLE` answer, not a hardcoded
  autocommit-only assumption; a sidecar reporting a transaction-capable value
  (1–4) allows manual commit and `SQLEndTran` forwarding. ADR 0036 as written
  (execution bit `supports_transactions = 23`, raw 102 forwarding) does not
  match this decision; a follow-up task/ADR revision is needed, and the rule
  `.claude/rules/odbc-connect.md:100-108` and `odbc-support.md:42` are updated
  with that follow-up.
- Resolved (2026-12-29, task `c4-2-end-tran-gate`): the host asks the sidecar's
  `SQL_TXN_CAPABLE` and gates `SQL_ATTR_AUTOCOMMIT`, `SQLGetConnectAttr(SQL_ATTR_AUTOCOMMIT)`,
  and `SQLEndTran` forwarding on its value; `SQL_TC_NONE` (or withheld bit 19)
  keeps the autocommit-only host gate (`01S02`/ON, local getter, no 102 frame),
  capability 1–4 forwards commit/rollback, and bit 23 is wire-compatibility
  only. ADR 0036 revised in place (still Proposed); `docs/developer/odbc-support.md`
  and `sidecar-guide.md` updated.
