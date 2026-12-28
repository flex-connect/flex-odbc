---
id: DEF-2026-12-11-connection-spec-claims-a-rejected-set-de
kind: def
state: resolved
status_text: resolved (2026-12-12 closeout)
title: Connection spec claims a rejected-set deadline-mirror test
date: 2026-12-11
track: odbc
order: 153
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: task-reviewer while reviewing
  `5-sql-connect-attr-sidecar-passthrough` (Phase 5)
- Observed: `docs/test-specs/phase-5/sql-attributes.md` ("Conformance tests")
  says the `attributes.rs` unit tests pin the deadline mirror "a rejected set
  leaves it unchanged". The unit tests pin that only
  `LOGIN_TIMEOUT`/`CONNECTION_TIMEOUT` update the mirror and that other
  identifiers leave it unchanged; the rejected-set path is the `connection.rs`
  success guard, which no test observes (the mirror is not directly
  observable).
- Expected: the spec claim matches the test surface.
- Needed: reword when the fixture may be edited again, or add a host-flow
  assertion that can observe the mirror. The shipped guard is correct; no
  implementation defect.
- Resolved 2026-12-12 by `fix/connection-spec-coverage`: the spec now names the
  two mirror unit tests (`connection_deadline_mirror_records_successful_timeout_sets`
  and `connection_deadline_mirror_ignores_other_attributes`) and states that
  the rejected-set guard in `sdk/src/odbc/ffi/connection.rs` is not observed
  because the mirror is not directly observable; the ABI rejected-value check
  reads the sidecar store. A timing-based host assertion was not added.
