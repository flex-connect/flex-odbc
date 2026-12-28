---
id: DEF-2026-12-15-bound-value-execute-captures-need-mock-s
kind: def
state: resolved
status_text: resolved (2026-12-19, 3-bound-value-execute-mock-modeling)
title: Bound-value execute captures need mock-sidecar query modeling
date: 2026-12-15
track: odbc
order: 96
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, while reconciling the new `SQLBindParameter`+`SQLExecute`
  captures with the replay
- Observed: six of the thirteen new scenarios replay green
  (`bind_parameter_execute_character_integer`, `_integer`, `_double`,
  `_double_to_decimal`, `_float`, `_null`). The mock sidecar models only the
  `select name from customers where customer_id = ?` literal lookup, so the
  remaining seven fail replay:
  - `_character_varchar` uses a `name = ?` predicate the mock does not model;
  - `_timestamp` uses `created_at = ?` and `_date_to_timestamp` a date cast,
    neither modeled;
  - `_input_output_value` and `_output_value` call
    `{call usp_parameter_echo(?, ?)}`; the mock does not model the call and
    returns deterministic output parameters (`40 + parameter`) instead of the
    procedure's value;
  - `_date` and `_time` are the SQLSRV32 `HYC00` deviation above.
- Expected: the reference and the host bind and execute these values; the
  capture asserts the observed rows and output write-backs.
- Needed: extend the mock's modeled statements with an equality predicate on a
  text column and a temporal predicate, and with a procedure call that echoes
  its input into an output parameter, so the replay can assert these captures.
  The scenarios stay `PENDING_REPLAY` until then.
- Status: resolved, mock-sidecar replay coverage.
- Resolved: task `3-bound-value-execute-mock-modeling`: the mock sidecar models
  the `name = ?`, `created_at = ?`, and `cast(created_at as date) = ?`
  predicates against the `customers` fixture and the
  `{call usp_parameter_echo(?, ?)}` echo procedure (output parameter 2 is input
  parameter 1 + 1), with the create/drop procedure setup DDL as modeled
  non-queries; the five scenarios (`bind_parameter_execute_character_varchar`,
  `bind_parameter_execute_timestamp`,
  `bind_parameter_execute_date_to_timestamp`,
  `bind_parameter_execute_input_output_value`, and
  `bind_parameter_execute_output_value`) move from `PENDING_REPLAY` to the
  golden set.
