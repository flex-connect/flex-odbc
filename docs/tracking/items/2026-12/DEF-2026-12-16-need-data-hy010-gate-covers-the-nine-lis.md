---
id: DEF-2026-12-16-need-data-hy010-gate-covers-the-nine-lis
kind: def
state: resolved
status_text: resolved (2026-12-19, 11-stmt-state-conformance + sqlsetconnectattr-need-data-gate)
title: Need-data `HY010` gate covers the nine listed entrypoints only
date: 2026-12-16
track: cross-cutting
order: 84
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, after the `10-call-lifetime` implementation.
- Observed: the task's Part 6 lists nine entrypoints to gate while
  `SQL_NEED_DATA` is open. The reference's `HY010` rows also cover
  `SQLNumResultCols`, `SQLDescribeCol`, `SQLColAttribute`, `SQLNumParams`,
  `SQLDescribeParam`, `SQLMoreResults`, `SQLFreeStmt`, and `SQLDisconnect`
  (and the other statement/connection calls), which still succeed in this
  slice.
- Expected: the reference requires `HY010` from every other statement or
  connection call during a data-at-execution sequence.
- Needed: a follow-up extends the gate matrix to the remaining entrypoints
  (fixture + coder), or the owner accepts the narrower matrix. This PR
  deliberately changes no behavior outside the nine listed.
- Resolved: `11-stmt-state-conformance` extended the need-data gate to every
  statement, catalog, and descriptor entrypoint (including `SQLNumResultCols`,
  `SQLDescribeCol(W)`, `SQLColAttribute(W)`, `SQLNumParams`,
  `SQLDescribeParam`, `SQLMoreResults`, `SQLFreeStmt`, and `SQLDisconnect`);
  task `sqlsetconnectattr-need-data-gate` added the remaining
  `SQLSetConnectAttr`/`SQLSetConnectAttrW` connection-level gate.
