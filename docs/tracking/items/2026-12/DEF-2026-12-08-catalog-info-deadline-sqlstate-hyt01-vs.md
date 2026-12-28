---
id: DEF-2026-12-08-catalog-info-deadline-sqlstate-hyt01-vs
kind: def
state: resolved
status_text: resolved (deviation)
title: Catalog/info deadline SQLSTATE: `HYT01` vs `SQLSetConnectAttr`'s `HYT00`
date: 2026-12-08
track: docs
order: 199
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-reviewer, while reviewing `7-grpc-only-slice1-contract`
  (Phase 7)
- Observed: the frozen table in
  `docs/test-specs/phase-7/grpc-only-transport.md` §3.2 and ADR 0007 decision 7
  assign `HYT01` to expiry of `SQL_ATTR_CONNECTION_TIMEOUT` on catalog and info
  requests. `SQLGetInfo` lists `HYT01` and `SQLTables` lists both, but the
  `SQLSetConnectAttr` description of `SQL_ATTR_CONNECTION_TIMEOUT` says the
  driver "should return SQLSTATE HYT00 (Timeout expired) anytime that it is
  possible to time out in a situation not associated with query execution or
  login" — exactly this case.
- Expected: one SQLSTATE per operation, fixed by the reference.
- Needed: none. Slice 2 settled it in
  `docs/test-specs/phase-7/grpc-only-slice2-deadlines.md`: `HYT01` stands.
  `SQLGetInfo` lists `HYT01` and no `HYT00`; `SQLTables` lists `HYT01` for the
  connection-timeout source and `HYT00` only for the query-timeout source. The
  catalog/info row of §3.2 selects `SQL_ATTR_CONNECTION_TIMEOUT`, so `HYT01`
  matches the source. The `SQLSetConnectAttr` `HYT00` sentence is the documented
  reference deviation; the frozen table is unchanged. Task
  `7-grpc-only-slice2-deadlines`.
