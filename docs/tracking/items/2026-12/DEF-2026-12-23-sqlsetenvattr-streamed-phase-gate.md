---
id: DEF-2026-12-23-sqlsetenvattr-streamed-phase-gate
kind: def
state: resolved
status_text: resolved (2026-12-24, data-at-execution-phase-gaps, PR #959)
title: `SQLSetEnvAttr` is not gated while a streamed output parameter is available
date: 2026-12-23
track: odbc
order: 20
source: docs/deferred/archive/2026-12.md
updated: 2026-12-31
---

- Function: SQLSetEnvAttr
- Task: data-at-execution-phase-gaps
- Found by: reviewer, while reviewing the streamed-output slice
- Observed: `sdk/src/odbc/ffi/env.rs` does not gate `SQLSetEnvAttr` while a
  statement has a streamed output parameter available. `SQL_ATTR_OUTPUT_NTS`
  succeeds, `SQL_ATTR_ODBC_VERSION` fails `HY010` only because connections
  exist, and `SQL_ATTR_CP_MATCH` is `HYC00`.
- Expected: the reference's `SQL_PARAM_DATA_AVAILABLE` function list makes
  `SQLSetEnvAttr` return `SQL_ERROR`/`HY010` while any statement on the
  environment has a streamed output parameter available.
- Needed: gate `SQLSetEnvAttr` (and consider `SQL_NEED_DATA` parity) with
  `HY010` while any statement on the environment has a streamed output
  parameter available, per the `SQL_PARAM_DATA_AVAILABLE` function list; the
  host currently allows it — `SQL_ATTR_OUTPUT_NTS` succeeds,
  `SQL_ATTR_ODBC_VERSION` fails `HY010` only because connections exist,
  `SQL_ATTR_CP_MATCH` is `HYC00`.
- PR: #959
- Resolved (2026-12-24, data-at-execution-phase-gaps): `SQLSetEnvAttr` returns
  `SQL_ERROR`/`HY010` on the environment handle while any live statement under
  any connection of the environment is in the streamed-output phase
  (`SQL_PARAM_DATA_AVAILABLE`) or in `SQL_NEED_DATA`. The gate runs after handle
  validation and diagnostic clear, before attribute/value validation and any
  request or state change, and applies to every attribute id; `SQLGetEnvAttr`
  stays allowed and behavior returns after the phase ends. Tests in
  `statement_streamed_output.rs`, `need_data_gate.rs`, and
  `environment_attributes.rs`.
