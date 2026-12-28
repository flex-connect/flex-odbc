---
id: DEF-2026-12-22-sqlsetpos-follow-up-refresh-failure-tests
kind: def
state: resolved
status_text: resolved (2026-12-23, static-cursor-self-update-detection)
title: SQLSetPos cross-page UPDATE follow-up REFRESH failure branches have no host-local tests
date: 2026-12-22
track: odbc
order: 26
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLSetPos
- Found by: reviewer, while `sqlsetpos-positioning`.
- Observed: the cross-page `SQL_UPDATE` follow-up `set_pos` REFRESH path in
  `set_pos_update_row` (`sdk/src/odbc/ffi/statement/fetch.rs`) has failure
  branches — empty page, operation error/`NoData`, unexpected reply,
  transport/timeout, and cursor closed — with no host-local coverage, because
  the mock `set-pos` mode has no hook to fail the second `set_pos` request.
- Expected: host-local coverage for each follow-up failure branch; a `NoData`
  follow-up reply maps to `HY109` (`InvalidCursorPosition`), and any
  non-success update result writes `SQL_ROW_ERROR` and returns `SQL_ERROR`.
- Needed: add a mock hook (e.g., fail the follow-up `set_pos` REFRESH) and a
  cross-page UPDATE scenario exercising the failure branches.
- Resolved (2026-12-23, static-cursor-self-update-detection): the `MOCK_SIDECAR_SET_POS_REFRESH_FAIL` knob and cross-page UPDATE follow-up REFRESH failure tests land in `test-harness/tests/statement_set_pos.rs`; the host maps the branches (empty page `HY000`, `NoData` `HY109`, other error reply SQLSTATE, unexpected `HY000`, transport `08S01`, timeout `HYT00`, closed cursor `HY010`, target status `SQL_ROW_ERROR`).
