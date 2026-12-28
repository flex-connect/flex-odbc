---
id: DEF-2026-12-19-sql-describe-param-timeout-sqlstate
kind: def
state: resolved
status_text: resolved (2026-12-22, sql-describe-param-timeout-sqlstate)
title: `SQLDescribeParam` timeout SQLSTATE `HYT00` vs the reference's `HYT01`
date: 2026-12-19
track: odbc
order: 50
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLDescribeParam
- Task: sql-describe-param-timeout-sqlstate
- Found by: reviewer, while `11-stmt-state-conformance` (scenario 11).
- Observed: `SQLDescribeParam` uses `SQL_ATTR_QUERY_TIMEOUT` and maps a timeout
  to `HYT00`; the reference page lists `HYT01` (connection timeout) and no
  `HYT00`. The task goal item 11 and scenario 11 pin `HYT00`.
- Expected: the reference lists `HYT01` for `SQLDescribeParam`; the task
  requires `SQL_ATTR_QUERY_TIMEOUT` (`HYT00`).
- Needed: decide whether to keep `HYT00` (documented deviation) or switch to
  `HYT01`; update the spec/test if changed.
- Resolved: the reference wins (CLAUDE.md precedence): the SQLDescribeParam
  reference page lists `HYT01` only and ties it to `SQL_ATTR_CONNECTION_TIMEOUT`;
  ADR 0007 and the frozen phase-7 deadline table already assign describe
  requests to `SQL_ATTR_CONNECTION_TIMEOUT`/`HYT01`. `SQLDescribeParam` now uses
  the DBC `SQL_ATTR_CONNECTION_TIMEOUT` deadline and reports `HYT01` on expiry.
  Catalog functions keep `SQL_ATTR_QUERY_TIMEOUT`/`HYT00` (their reference
  pages list `HYT00`); `SQLGetInfo` stays on
  `SQL_ATTR_CONNECTION_TIMEOUT`/`HYT01`. The phase-11 spec,
  `test-harness/tests/stmt_state_conformance.rs` scenario 11, and
  `test-harness/tests/ipc_deadline.rs` are revised. The
  `.claude/rules/wire-protocol.md` deadline wording moves `SQLDescribeParam`
  back to the connection-timeout group through a separate operator-applied
  draft (`DEF-2026-12-22-describe-param-timeout-wire-rule`).
