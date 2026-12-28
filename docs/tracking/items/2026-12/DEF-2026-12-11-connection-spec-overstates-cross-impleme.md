---
id: DEF-2026-12-11-connection-spec-overstates-cross-impleme
kind: def
state: resolved
status_text: resolved (2026-12-12 closeout)
title: Connection spec overstates cross-implementation harness coverage
date: 2026-12-11
track: odbc
order: 152
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetStmtAttr, SQLGetStmtAttr, SQLSetConnectAttr, SQLGetConnectAttr
- Found by: task-reviewer while reviewing
  `5-sql-connect-attr-sidecar-passthrough` (Phase 5)
- Observed: `docs/test-specs/phase-5/sql-attributes.md` ("Conformance tests")
  says "Cross-implementation runs cover the connection forms against each
  sample." The `flex-odbc-test-harness --library` / `--dll` lifecycle does not
  call `SQLSetConnectAttr`/`SQLGetConnectAttr`; the per-sample policy is covered
  by the Rust unit tests and the new C# `ConnectionPolicyTests` / Java
  `ConnectionPolicyTest`, not by the harness tier.
- Expected: the spec says which tier exercises the connection forms.
- Needed: reword when the fixture may be edited again, or add a connection
  attribute round trip to the harness lifecycle as its own change. No
  implementation defect.
- Resolved 2026-12-12 by `fix/connection-spec-coverage`: the spec's
  `Conformance tests` section now names the SDK conformance tier
  (`test-harness/tests/connection_attributes.rs` against the mock), the ABI tier
  (`sdk/abi-tests/tests/connect.rs::connection_attributes_through_the_dll`),
  and the per-sample unit tests (Rust `ConnectionHandler`, C#
  `ConnectionPolicyTests`, Java `ConnectionPolicyTest`), and states that the
  cross-implementation lifecycle and replay scenarios call no
  connection-attribute entrypoint.
