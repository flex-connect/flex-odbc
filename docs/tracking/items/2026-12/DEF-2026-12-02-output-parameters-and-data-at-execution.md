---
id: DEF-2026-12-02-output-parameters-and-data-at-execution
kind: def
state: resolved
status_text: resolved
title: Output parameters and data-at-execution are not implemented
date: 2026-12-02
track: odbc
order: 364
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLBindParameter
- Found by: tester, while writing the Phase 3 spec
- Observed: `SQL_PARAM_OUTPUT`, `SQL_PARAM_INPUT_OUTPUT`, and the ODBC 3.8
  streamed kinds return `SQL_ERROR`/`HYC00`. A `SQL_PARAM_INPUT` with a null
  value and a data-at-execution indicator is accepted at bind, but
  `SQLParamData`/`SQLPutData` are not exported, so `SQLExecute`/`SQLExecDirect`
  report `SQL_ERROR`/`HYC00` without sending a request.
- Capture (2026-12-11, SQLSRV32): `SQL_PARAM_OUTPUT` and
  `SQL_PARAM_INPUT_OUTPUT` bind successfully (`bind_parameter_output_kind`,
  `bind_parameter_input_output_kind`), so the host's bind-time `HYC00` was a
  deviation. The legacy Driver Manager rejects the two streamed kinds with
  `HY105` (`bind_parameter_streamed_output_kinds`), contradicting the reference,
  which defines them and notes "the driver manager will not generate an error
  for an invalid SQL type". A null value with `SQL_DATA_AT_EXEC` (value -2)
  binds successfully, so `bind_parameter_null_value_data_at_exec` replays green.
- Resolved (2026-12-11, `feat/bind-parameter-output`): the bind-time `HYC00` for
  `SQL_PARAM_OUTPUT`/`SQL_PARAM_INPUT_OUTPUT` is gone. The host now binds both
  kinds, sends the direction as `Parameter.input_output_type`, and writes the
  sidecar's `OperationResponse.output_parameters` back through the SQLGetData
  SQL-to-C matrix after a successful reply (NULL/absent -> `SQL_NULL_DATA`,
  `01004` truncation, the SQLGetData conversion SQLSTATEs, and no write-back on
  a failed reply). Output support is capability-negotiated by
  `HelloResponse.supports_output_parameters`; a sidecar without it makes execute
  `HYC00` before any frame. `bind_parameter_output_kind` and
  `bind_parameter_input_output_kind` are now golden; the streamed kinds remain
  `PENDING_REPLAY` (DM `HY105`, host `HYC00`).
- Resolved (2026-12-12, `feat/param-data-put-data`): `SQLParamData` and
  `SQLPutData` are exported. A bound input parameter with `SQL_DATA_AT_EXEC` or
  `SQL_LEN_DATA_AT_EXEC` makes `SQLExecDirect`/`SQLExecute` return
  `SQL_NEED_DATA` with no request; the host assembles the chunks and sends the
  ordinary parameter snapshot on the final `SQLParamData`. The scenario set is
  golden except `put_data_null_then_data`, which stays `PENDING_REPLAY` for the
  documented capture deviation below.
- Resolved (2026-12-20, task `streamed-parameter-kinds`, partial): the host
  accepts `SQL_PARAM_INPUT_OUTPUT_STREAM` (8) and `SQL_PARAM_OUTPUT_STREAM`
  (16) at bind (`SQL_SUCCESS`, `SQL_DESC_PARAMETER_TYPE` 8/16 on the IPD and
  APD) and enforces the reference's execute-time `07007` rule for kind 8 (an
  input bound buffer is not allowed; the indicator must be `SQL_NULL_DATA`,
  `SQL_DEFAULT_PARAM`, `SQL_LEN_DATA_AT_EXEC(len)`, or `SQL_DATA_AT_EXEC`).
  After the `07007` check, a statement with a streamed-kind binding returns
  `SQL_ERROR`/`HYC00` at `SQLExecute`/`SQLExecDirect` before any frame and
  before the data-at-execution `SQL_NEED_DATA` path. The capture
  `bind_parameter_streamed_output_kinds` stays `PENDING_REPLAY` (the legacy
  SQLSRV32 Driver Manager rejects the kinds with `HY105` before the driver
  sees the call); no new capture is possible through that Driver Manager.
- Needed: the remaining streaming slice — the `SQL_PARAM_DATA_AVAILABLE` state
  machine, `SQLGetData` on parameters, the `SQLParamData` token, `SQLMoreResults`
  for streamed output, and deferred bound output write-back — still returns
  `HYC00` at execute; it is a separate surface from data-at-execution.
- Resolved (2026-12-23, task `sql-bind-parameter-streamed-output`): the
  streaming slice is implemented. Kind 8/16 map to wire `input_output_type`
  2/4; execute enters the streamed-output phase returning
  `SQL_PARAM_DATA_AVAILABLE` (101) when there is no result set or warning;
  `SQLParamData` reports bound tokens in ascending parameter order and the
  final call writes deferred bound kinds 2/4 outputs; `SQLGetData` reads
  parameters with the SQL-to-C matrix; `SQLMoreResults` drains the batch then
  activates a pending stream; parameter arrays stream one phase per set; and
  the active-phase gate whitelists cancel/close/drop/unbind/free/disconnect.
  `SQL_GETDATA_EXTENSIONS` reports 23 (`SQL_GD_OUTPUT_PARAMS`). The legacy
  Driver Manager capture `bind_parameter_streamed_output_kinds` stays
  `PENDING_REPLAY` (DM `HY105`). Tests: `statement_streamed_output` (SDK),
  `streamed_output_parameters_through_the_dll` (ABI).
