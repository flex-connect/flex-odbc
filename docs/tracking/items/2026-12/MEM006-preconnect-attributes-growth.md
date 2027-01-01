---
id: MEM006-preconnect-attributes-growth
kind: issue
state: resolved
status_text: resolved (2026-12-28, task refactor-m6-preconnect-attr-cap, PR #1039)
title: `Connection.pre_connect_attributes` grows per successful pre-connect forwarded set with no dedup or cap and is not cleared on connect.
date: 2026-12-27
track: memory
priority: low
effort: M
rationale: `Connection.pre_connect_attributes` grows per successful pre-connect forwarded set with no dedup or cap and is not cleared on connect.
evidence: `odbc/handles/connection.rs`, `odbc/ffi/connection.rs`, `odbc/connect.rs`
action: Clear the record after a successful replay in `connect.rs` (or dedup by attribute in `record_pre_connect_attribute`). One file, no wire change.
source: docs/memory/agreed-findings.md
plan: PT-25
updated: 2026-12-28
---

**Evidence (allocation/retention edge).** `Connection.pre_connect_attributes:
Mutex<Vec<(SQLINTEGER, set_attribute_request::Value)>>`
(`sdk/src/odbc/handles/connection.rs:72`); `record_pre_connect_attribute`
pushes without dedup or cap (`:165-173`). Every successful forwarded
`SQLSetConnectAttr` while `!dbc.is_connected()` records one entry
(`sdk/src/odbc/ffi/connection.rs:1767-1769`), including a text value up to
`MAX_STRING_BYTES` (1 MiB). `replay_pre_connect_attributes` iterates a clone
(`sdk/src/odbc/connect.rs:1064,1110-1116`) and does not clear the record; the
only clear is `Connection::release` (`connection.rs:398`). The test
`connect.rs:3738-3774` never connects, so it confirms only that
`SQLFreeHandle(DBC)` clears the record; no test covers post-connect retention.

**Release edges.** Cleared on `SQLFreeHandle(DBC)` via `release`
(`connection.rs:398`); dropped with the connection `Arc` on registry free.
Not cleared on connect, disconnect, or reconnect.

**Proof status.** `code-path` — the push edge, the missing clear on connect,
and the free edge are read from control flow; no byte count asserted.

**Problem.** Repeated pre-connect sets accumulate duplicate entries and the
whole record is retained for the connection lifetime after connect.

**Smallest fix (one PR).** Clear the record after a successful replay in
`connect.rs` (or dedup by attribute in `record_pre_connect_attribute`). One
file, no wire change.

**Scope.** One reviewable PR. **Status:** open.

- Resolved (2026-12-28, task refactor-m6-preconnect-attr-cap, PR #1039): the pre-connect attribute record is cleared after a successful replay.

- Task: refactor-m6-preconnect-attr-cap
