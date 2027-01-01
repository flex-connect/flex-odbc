---
paths:
  - "sdk/src/odbc/descriptor/**"
  - "sdk/src/odbc/descriptor/**/*"
  - "sdk/src/odbc/parameters.rs"
  - "sdk/src/odbc/convert/parameter/**"
  - "sdk/src/odbc/convert/parameter/**/*"
  - "sdk/src/odbc/ffi/statement/array.rs"
  - "sdk/src/odbc/ffi/statement/descriptor.rs"
  - "sdk/src/odbc/ffi/statement/exec.rs"
  - "sdk/abi-tests/tests/statement_execution.rs"
  - "sdk/abi-tests/tests/statement_descriptor.rs"
  - "docs/test-specs/phase-3/**"
  - "docs/test-specs/phase-3/**/*"
  - "docs/test-specs/phase-9/**"
  - "docs/test-specs/phase-9/**/*"
  - "tools/sqlserver-baseline/Scenarios/BindScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/StatementScenarios.cs"
  - "tools/sqlserver-baseline/Scenarios/DescriptorScenarios.cs"
---

## ODBC bind and data-at-execution

- `SQLBindCol` is host-local ARD state and sends nothing to the sidecar; the
  next `SQLFetch` writes the binding (column-wise, single-row only). A null
  `TargetValuePtr` with a null `StrLen_or_IndPtr` unbinds and succeeds even
  when the column was not bound; a null `TargetValuePtr` with a non-null
  `StrLen_or_IndPtr` is an indicator-only binding that keeps the
  length/indicator pointer and writes the converted length or `SQL_NULL_DATA`
  with no data buffer (no `01004`); column 0 with a null `TargetValuePtr`
  releases the bookmark binding regardless of `StrLen_or_IndPtr`; column 0
  (bookmarks off) and a column past an executed or prepared result are
  `07009`;
  an unknown C target is `HY003`; a negative `BufferLength` is `HY090`; a stale
  handle or disconnected connection is `SQL_INVALID_HANDLE`. Before an execute
  the column check is deferred. Column 0 is the bookmark column (ADR 0010
  decision 12): with bookmarks off it is `07009` (after the C-type `HY003` and
  negative-buffer `HY090` checks); `SQL_UB_VARIABLE` requires
  `SQL_C_VARBOOKMARK` (else `07006`) and `BufferLength` 8 (else `HY090`);
  `SQL_UB_FIXED` requires `SQL_C_BOOKMARK` (else `07006`). A bound bookmark
  fetch writes the 1-based snapshot position at the mode's width (8-byte
  little-endian for variable, 4-byte for fixed) and reports `SQL_NULL_DATA`
  for a forward-only row. `SQL_C_DEFAULT`, `SQL_C_NUMERIC`,
  `SQL_C_BINARY`, `SQL_C_GUID`, and the interval C targets bind successfully
  and their fetch conversion is implemented; `SQL_C_BINARY` converts every
  representable source family to the canonical little-endian image (character
  text bytes with the entrypoint's `01004` part read, exact numeric at its
  natural width or exact decimal text, approximate IEEE-754 LE, one bit byte,
  and the temporal `SQL_C_TYPE_*` struct bytes), and the non-character
  families reject an undersized buffer with `22003`. A failed bind
  leaves the earlier binding
  unchanged and does not grow `SQL_DESC_COUNT`. `SQL_DESC_COUNT` is the highest
  bound column, including an indicator-only column; unbinding that column
  lowers the count to the highest remaining binding. Bindings survive
  `SQLPrepare`, `SQLExecDirect`, `SQLCloseCursor`, and
  `SQLFreeStmt(SQL_CLOSE)`; `SQLFreeStmt(SQL_UNBIND)` clears the ordinary
  column bindings and resets `SQL_DESC_COUNT` to 0 while keeping the bookmark
  record and its binding, and statement free drops them. A
  bound fetch writes fixed targets at the C type's size (ignoring
  `BufferLength`) and character targets at `BufferLength` bytes with the
  converted length in the indicator; a NULL cell leaves the data buffer
  untouched and sets `SQL_NULL_DATA`. An indicator-only binding writes only
  the indicator/octet-length cells (the converted length or `SQL_NULL_DATA`)
  and no data buffer; conversion still runs, and a too-small `BufferLength`
  reports the full converted length with `SQL_SUCCESS` (no `01004`). Row-wise
  and array binding are
  implemented: `SQL_ATTR_ROW_BIND_TYPE` stores a positive row size in the ARD
  header, and `SQL_ATTR_ROW_ARRAY_SIZE`, `SQL_ATTR_ROW_STATUS_PTR`,
  `SQL_ATTR_ROWS_FETCHED_PTR`, and `SQL_ATTR_ROW_BIND_OFFSET_PTR` are honored
  by the block-rowset fetch path.
- `SQLBindParameter` is host-local APD state and sends nothing to the sidecar
  at bind time. A `ParameterNumber` below
  1 is `07009`. `SQL_PARAM_INPUT`, `SQL_PARAM_INPUT_OUTPUT`, and
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); the ODBC 3.8 streamed kinds
  (the Windows SDK values 8 and 16) bind (`SQL_SUCCESS`), map to wire
  `input_output_type` 2/4, send no input and ignore the indicator for kind 16,
  discard output when both pointers are null, and are `07007` at execute when a
  kind-8 indicator is not `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`,
  `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)`; a kind-8
  data-at-execution marker enters `SQL_NEED_DATA` and the final
  data-at-execution `SQLParamData` returns the execute code; any other value is
  `HY105`. An unknown
  `ValueType` is `HY003` (the C targets above, and the date/time C targets
  including the ODBC 2.x `SQL_C_DATE`/`SQL_C_TIME`/`SQL_C_TIMESTAMP`
  identifiers 9/10/11, bind successfully) and an invalid `ParameterType` is
  `HY004`; a null `StrLen_or_IndPtr` with a non-null
  `ParameterValuePtr` is accepted for input, input/output, and output (the
  reference assumes a non-NULL input value; character data is read
  NUL-terminated and a fixed C type at its C size, and an output parameter
  ignores the indicator at input); `SQL_PARAM_OUTPUT` with both
  `ParameterValuePtr` and `StrLen_or_IndPtr` null discards the output value,
  and a null value with an ordinary indicator (not `SQL_NULL_DATA` or a
  data-at-execution marker) stays host-defined `HY009`; a negative
  `BufferLength` is `HY090`; the `ColumnSize` and `DecimalDigits` arguments are
  validated only for the SQL types the reference maps: `ColumnSize` as the
  character/binary/datetime/interval length or the exact/approximate numeric
  precision, and `DecimalDigits` as the
  `SQL_TYPE_TIME`/`SQL_TYPE_TIMESTAMP`/interval-second precision or the
  `SQL_NUMERIC`/`SQL_DECIMAL` scale. A mapped value outside the descriptor's
  range is `HY104`; for every other type both arguments are ignored and do not
  fail the bind, and an unrepresentable ignored `ColumnSize` records a
  representable APD placeholder (the value is unused). A null
  `ParameterValuePtr` is not an unbind: it is a NULL parameter when the
  indicator is `SQL_NULL_DATA` or a data-at-execution marker, and any other
  indicator is `HY009`. A successful bind replaces an earlier binding for that
  number, grows the APD `SQL_DESC_COUNT` to the highest bound number, and
  records the C and SQL types, kind, value/indicator pointers, buffer length,
  `ColumnSize`, and `DecimalDigits`; a failed bind leaves the earlier binding
  unchanged. Each `SQLExecDirect`/`SQLExecute` snapshots the bindings and sends
  them as `repeated Parameter { number, sql_type, value, input_output_type }`,
  converting the C value to the bound SQL type (ADR 0004); `input_output_type`
  is 0 for input, 2 for input/output, and 4 for output, and an output-only
  parameter carries its direction with no input value; a
  `SQL_PARAM_OUTPUT_STREAM` binding with both pointers null discards the
  output. An output-capable binding (including the streamed kinds) requires
  `HelloResponse.supports_output_parameters` (else `HYC00` before any request
  after the kind-8 `07007` check); without a streamed-kind binding, a successful
  reply writes `OperationResponse.output_parameters` back into the bound buffers
  with the SQL-to-C matrix (a NULL or absent value sets `SQL_NULL_DATA` and
  leaves the data buffer untouched; a warning is `SQL_SUCCESS_WITH_INFO`); with
  a streamed-kind binding, pending streamed outputs enter the streamed-output
  phase, execute returns `SQL_PARAM_DATA_AVAILABLE` (101) when there is no
  result set or warning (otherwise `SQL_SUCCESS`/`SQL_SUCCESS_WITH_INFO`), the
  parameters are reported in ascending parameter order, an explicit NULL cell
  is available, an absent record is skipped, bound kinds 2/4 write-back is
  deferred to the final streamed `SQLParamData` and unchanged at execute, and
  nothing is written on failure, cancel, close, drop, or discard; a parameter
  array streams one phase per set with per-set deferred write-back. Bindings
  persist across executes until `SQL_RESET_PARAMS` clears the APD
  (`SQL_UNBIND` resets the ARD instead).
- `SQLParamData` and `SQLPutData` drive data-at-execution (ANSI only). When a
  binding's indicator is `SQL_DATA_AT_EXEC` or `SQL_LEN_DATA_AT_EXEC(length)`,
  `SQLExecDirect`/`SQLExecute` validates the other bindings, checks the output
  capability, enters the need-data state without sending a request, and
  returns `SQL_NEED_DATA` (99). `SQLParamData` reports the bound
  `ParameterValuePtr` token in ascending parameter order; a null `ValuePtrPtr`
  while the sequence is active is `HY009`, a second `SQLParamData` without an
  intervening `SQLPutData` is `HY010`, and a call with no active sequence is
  `HY010`. `SQLPutData` supplies one chunk: `SQL_NULL_DATA` supplies NULL
  (`HY020` for data after NULL or NULL after data), `SQL_DEFAULT_PARAM` is
  `07S01`, a null `DataPtr` with a non-zero length is `HY009`, and any other
  negative length except `SQL_NTS` is `HY090`; only character C data to a
  character or binary SQL target may be chunked, and every other repeat is
  `HY019`. `SQLPutData` outside the sequence or before the parameter's token
  is reported is `HY010`. The final `SQLParamData` assembles the chunks and
  executes once, returning the execute code (`SQL_NO_DATA` for a zero-row
  searched DML); the sequence is cleared whether that execution succeeds or
  fails. During a streamed-output phase, `SQLParamData` reports each streamed
  parameter's bound `ParameterValuePtr` token in ascending parameter order
  (`SQL_PARAM_DATA_AVAILABLE`), clears the previous parameter's read state, and
  the call after the last parameter completes the phase (`SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`, writing deferred bound kinds 2/4 outputs); a null
  `ValuePtrPtr` is `HY009`, and a call with neither phase active (or after the
  phase completes) is `HY010`. Column data-at-execution for `SQLBulkOperations` and `SQLSetPos` is
  implemented: the call returns `SQL_NEED_DATA`, `SQLParamData` reports the
  bound `TargetValuePtr` address row-major, `SQLPutData` supplies column
  chunks under the same rules, the final `SQLParamData` performs the
  bulk/setpos operation, and `SQLCancel` ends the sequence. While a statement
  is in `SQL_NEED_DATA`, every other statement,
  catalog, and descriptor entrypoint, `SQLSetConnectAttr`/`SQLSetConnectAttrW`,
  `SQLSetEnvAttr`, `SQLDisconnect`, and `SQLFreeHandle(SQL_HANDLE_STMT)` are
  `HY010`. While a streamed-output phase
  is active, every function outside the reference's allowed list is `HY010`
  before any request; `SQLParamData`, `SQLGetData` (parameter reads),
  `SQLMoreResults`, `SQLCancel`/`SQLCancelHandle` (ending the phase with
  `SQL_SUCCESS` and no request), `SQLCloseCursor`, `SQLFreeStmt` (`SQL_CLOSE`,
  `SQL_DROP`, or `SQL_UNBIND`), `SQLFreeHandle(SQL_HANDLE_STMT)`,
  `SQLDisconnect`, and the allowed read and descriptor entrypoints stay
  available; closing, dropping, freeing, or disconnecting discards pending
  outputs without writing bound buffers.
