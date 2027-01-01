---
id: WIR019-sql-txn-capable-stays-at-the-reference-d
kind: def
state: resolved
status_text: resolved (2026-12-23, task sql-txn-capable-forwarding)
title: `SQL_TXN_CAPABLE` stays at the reference default and is not forwarded
date: 2026-12-17
track: wire
order: 62
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, task `10-type-binding-conformance` (F6).
- Observed: InfoType 26 has no override name and falls to the reference default
  (`Integer(0)` = `SQL_TC_NONE`). The samples' backends (H2, SQL Server) do
  support transactions, and `SQL_ATTR_AUTOCOMMIT`/`SQL_ATTR_TXN_ISOLATION` are
  forwarded, so the capability report understates the data source.
- Needed: a forwarding decision — a `get_info` extension or a capability bit in
  `HelloResponse` — with an ADR. This slice deliberately leaves the value
  unchanged (spec Part 3).
- Proposed: ADR 0027 (`docs/adr/0027-sql-txn-capable-forwarding.md`, grill
  notes `docs/adr/grill-notes/0027-sql-txn-capable-forwarding-grill-notes.md`) is Proposed
  (2026-12-20; PR #865, commit `076937f1`): one additive capability bit,
  `HelloResponse.supports_txn_capable = 19`, gates forwarding the connection's
  `SQL_TXN_CAPABLE` through the existing `get_info` request (`info_type = 46`,
  the existing `GetInfoResponse.number` arm); absent or false keeps
  `SQL_TC_NONE` (0) with no request; no `PROTOCOL_VERSION` bump. The ADR
  corrects the InfoType id to 46 (`InfoType 26` is
  `SQL_DEFAULT_TXN_ISOLATION`). No proto or host behavior changed yet.
- Needed: the owner approves ADR 0027 (Status to `Accepted`), then the
  follow-up Slice 1 implementation task lands the bit, host forwarding, the
  mock and sample hello literals, the `get_info_txn_capable` scenario source
  with the operator's re-capture, and the tests. The H2 transaction-policy ADR
  (CMP002-autocommit-endtran-txn-capable) owns the final transaction capability shape.
- Resolved (2026-12-23): ADR 0027 Slice 1 landed as #885 (commit `8b09e004`):
  `HelloResponse.supports_txn_capable = 19` gates forwarding `SQL_TXN_CAPABLE`
  (InfoType 46) through the connection-scoped `get_info` request, keeping
  `SQL_TC_NONE` when absent or false.
