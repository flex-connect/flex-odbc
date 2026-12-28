---
id: DEF-2026-12-19-sqlsetconnectattr-need-data-gate
kind: def
state: resolved
status_text: resolved (2026-12-19, sqlsetconnectattr-need-data-gate)
title: `SQLSetConnectAttr` lacks the need-data gate
date: 2026-12-19
track: odbc
order: 49
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetConnectAttr
- Found by: reviewer, while `11-stmt-state-conformance`.
- Observed: `set_connect_attr` (`sdk/src/odbc/ffi/connection.rs`) has no
  `has_pending_need_data(&dbc)` gate; the reference's `SQLSetConnectAttr`
  `HY010` covers a statement on the connection in `SQL_NEED_DATA`. The task's
  14 divergences did not list this entrypoint.
- Expected: `SQLSetConnectAttr`/`SQLSetConnectAttrW` return `SQL_ERROR`/`HY010`
  when a statement on the connection is in `SQL_NEED_DATA`.
- Needed: add the gate (the `has_pending_need_data` helper already exists for
  `SQLDisconnect`) and a conformance test in a follow-up.
- Resolved: task `sqlsetconnectattr-need-data-gate`: `set_connect_attr` checks
  `has_pending_need_data(&dbc)` after clearing diagnostics and before the
  pending-result, packet-size, and read-only gates, posting `HY010` on the DBC
  and returning `SQL_ERROR` with no request; `test-harness/tests/need_data_gate.rs`
  pins both the ANSI and wide forms and the no-request rule.
