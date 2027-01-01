# SQLBindParameter streamed output slice — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLCancel`, `SQLBindParameter`,
  `SQLParamData`/`SQLPutData`, `SQLGetData`, `SQLMoreResults`, `SQLGetInfo`,
  `SQLCloseCursor`, `SQLFreeStmt`, `SQLFreeHandle`, and `SQLDisconnect`
  bullets.
- Status: proposed 2026-12-23 by task `sql-bind-parameter-streamed-output`;
  the lane cannot write `.claude/`.
- Contract: the ODBC 3.8 streamed output parameter surface
  (`SQL_PARAM_INPUT_OUTPUT_STREAM` 8, `SQL_PARAM_OUTPUT_STREAM` 16,
  `SQL_PARAM_DATA_AVAILABLE` 101, `SQL_GD_OUTPUT_PARAMS`, `SQLGetData` on
  parameters, `SQLMoreResults`, deferred bound output write-back, and the
  active-phase function list). Spec:
  `docs/test-specs/phase-3/sql-bind-parameter-streamed-kinds.md`. Host changes:
  `sdk/src/odbc/ffi/statement/` (`exec.rs`, `fetch.rs`, `array.rs`,
  `attributes.rs`, `catalog.rs`, `bulk.rs`, `descriptor.rs`, `mod.rs`),
  `sdk/src/odbc/handles/` (`statement.rs`, `connection.rs`),
  `sdk/src/odbc/convert/parameter/`, `sdk/src/odbc/result_set.rs`,
  `sdk/src/odbc/ffi/cancel.rs`, `sdk/src/odbc/ffi/connection.rs`,
  `sdk/src/odbc/info.rs`, and `sdk/src/odbc/mod.rs`. Tests:
  `test-harness/tests/statement_streamed_output.rs` and
  `sdk/abi-tests/tests/statement_execution.rs`
  (`streamed_output_parameters_through_the_dll`).

## How to apply

Replace each **Before** fragment with its **After** fragment verbatim. The
fragments below are disjoint; do not reflow surrounding lines.

## 1. SQLCancel

### Before (verbatim)

```markdown
  statement operation is in flight. A statement cancel with no request in
  flight ends an open `SQL_NEED_DATA` sequence in the host and returns
  `SQL_SUCCESS`; the cancel leaves the original operation's diagnostic records
```

### After (verbatim replacement)

```markdown
  statement operation is in flight. A statement cancel with no request in
  flight ends an open `SQL_NEED_DATA` sequence or streamed-output phase in the
  host and returns `SQL_SUCCESS`; the cancel leaves the original operation's
  diagnostic records
```

## 2. SQLBindParameter — streamed kinds

### Before (verbatim)

```markdown
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); the ODBC 3.8 streamed kinds
  (the Windows SDK values 8 and 16) bind (`SQL_SUCCESS`), a kind-8 input bound
  buffer is `07007` at execute, and the unimplemented streaming slice is
  `HYC00` at execute before any request; any other value is `HY105`.
```

### After (verbatim replacement)

```markdown
  `SQL_PARAM_OUTPUT` are implemented (ADR 0004); the ODBC 3.8 streamed kinds
  (the Windows SDK values 8 and 16) bind (`SQL_SUCCESS`), map to wire
  `input_output_type` 2/4, send no input and ignore the indicator for kind 16,
  discard output when both pointers are null, and are `07007` at execute when a
  kind-8 indicator is not `SQL_NULL_DATA`, `SQL_DEFAULT_PARAM`,
  `SQL_DATA_AT_EXEC`, or `SQL_LEN_DATA_AT_EXEC(len)`; a kind-8
  data-at-execution marker enters `SQL_NEED_DATA` and the final
  data-at-execution `SQLParamData` returns the execute code; any other value is
  `HY105`.
```

## 3. SQLBindParameter — output write-back and streamed phase

### Before (verbatim)

```markdown
  parameter carries its direction with no input value. An output-capable
  binding requires `HelloResponse.supports_output_parameters` (else `HYC00`
  before any request); a successful reply writes
  `OperationResponse.output_parameters` back into the bound buffers with the
  SQL-to-C matrix (a NULL or absent value sets `SQL_NULL_DATA` and leaves the
  data buffer untouched; a warning is `SQL_SUCCESS_WITH_INFO`). Bindings
  persist across executes until `SQL_RESET_PARAMS` clears the APD
  (`SQL_UNBIND` resets the ARD instead).
```

### After (verbatim replacement)

```markdown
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
```

## 4. SQLParamData / SQLPutData

### Before (verbatim)

```markdown
  The final `SQLParamData` assembles the chunks and
  executes once, returning the execute code (`SQL_NO_DATA` for a zero-row
  searched DML); the sequence is cleared whether that execution succeeds or
  fails. While a statement is in `SQL_NEED_DATA`, every other statement,
  catalog, and descriptor entrypoint, `SQLSetConnectAttr`/`SQLSetConnectAttrW`,
  `SQLDisconnect`, and `SQLFreeHandle(SQL_HANDLE_STMT)` are `HY010`.
```

### After (verbatim replacement)

```markdown
  The final `SQLParamData` assembles the chunks and
  executes once, returning the execute code (`SQL_NO_DATA` for a zero-row
  searched DML); the sequence is cleared whether that execution succeeds or
  fails. During a streamed-output phase, `SQLParamData` reports each streamed
  parameter's bound `ParameterValuePtr` token in ascending parameter order
  (`SQL_PARAM_DATA_AVAILABLE`), clears the previous parameter's read state, and
  the call after the last parameter completes the phase (`SQL_SUCCESS` or
  `SQL_SUCCESS_WITH_INFO`, writing deferred bound kinds 2/4 outputs); a null
  `ValuePtrPtr` is `HY009`, a second `SQLParamData` without a token advance is
  `HY010`, and a call with neither phase active is `HY010`. While a statement
  is in `SQL_NEED_DATA`, every other statement, catalog, and descriptor
  entrypoint, `SQLSetConnectAttr`/`SQLSetConnectAttrW`, `SQLDisconnect`, and
  `SQLFreeHandle(SQL_HANDLE_STMT)` are `HY010`. While a streamed-output phase
  is active, every function outside the reference's allowed list is `HY010`
  before any request; `SQLParamData`, `SQLGetData` (parameter reads),
  `SQLMoreResults`, `SQLCancel`/`SQLCancelHandle` (ending the phase with
  `SQL_SUCCESS` and no request), `SQLCloseCursor`, `SQLFreeStmt` (`SQL_CLOSE`,
  `SQL_DROP`, or `SQL_UNBIND`), `SQLFreeHandle(SQL_HANDLE_STMT)`,
  `SQLDisconnect`, and the allowed read and descriptor entrypoints stay
  available; closing, dropping, freeing, or disconnecting discards pending
  outputs without writing bound buffers.
```

## 5. SQLGetData

### Before (verbatim)

```markdown
  and fetch/execute/page replacement reset the read. A consumed column —
  including a NULL cell — answers `SQL_NO_DATA` for every target. `SQLGetData`
  still reads a cell for a column that is also bound (the captured
  bound-column `07009` is Driver-Manager-only).
```

### After (verbatim replacement)

```markdown
  and fetch/execute/page replacement reset the read. A consumed column —
  including a NULL cell — answers `SQL_NO_DATA` for every target. `SQLGetData`
  still reads a cell for a column that is also bound (the captured
  bound-column `07009` is Driver-Manager-only). During a streamed-output phase,
  `SQLGetData` reads the current streamed parameter by its 1-based ordinal with
  the same matrix and read-state rules: `SQL_APD_TYPE` resolves the binding's C
  type, `SQL_ARD_TYPE` and unknown targets are `HY003`, before the token is
  `HY010`, a wrong ordinal is `07009`, a consumed parameter is `SQL_NO_DATA`, a
  null target is `HY009`, and an explicit NULL cell reports `SQL_NULL_DATA`.
```

## 6. SQLMoreResults

### Before (verbatim)

```markdown
  `SQLRowCount` is the reference's `SQL_NO_DATA` (the captured
  `SQL_SUCCESS`/0 is a documented deviation). `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` discard the remaining sets through `free_cursor`. A
  sidecar rejection is mapped through the reply, an unexpected reply is
  `HY000`, and a transport failure is `08S01` with the sidecar shut down; a
  stale or disconnected handle is `SQL_INVALID_HANDLE`.
```

### After (verbatim replacement)

```markdown
  `SQLRowCount` is the reference's `SQL_NO_DATA` (the captured
  `SQL_SUCCESS`/0 is a documented deviation). `SQLCloseCursor` and
  `SQLFreeStmt(SQL_CLOSE)` discard the remaining sets through `free_cursor`.
  With streamed outputs, a pending phase becomes active after the batch drains
  and returns `SQL_PARAM_DATA_AVAILABLE`; during an active streamed phase
  `SQLMoreResults` advances parameter-array sets host-locally, discards the
  remaining streamed outputs at the end, and reports `SQL_NO_DATA`. A sidecar
  rejection is mapped through the reply, an unexpected reply is `HY000`, and a
  transport failure is `08S01` with the sidecar shut down; a stale or
  disconnected handle is `SQL_INVALID_HANDLE`.
```

## 7. SQLGetInfo

### Before (verbatim)

```markdown
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK`, `SQLUINTEGER` 7) are host-local;
```

### After (verbatim replacement)

```markdown
  and `SQL_GETDATA_EXTENSIONS` (`SQL_GD_ANY_COLUMN | SQL_GD_ANY_ORDER |
  SQL_GD_BLOCK | SQL_GD_OUTPUT_PARAMS`, `SQLUINTEGER` 23) are host-local;
```

## 8. SQLCloseCursor

### Before (verbatim)

```markdown
  which succeeds), including in the prepared state; a stale handle or a
  disconnected connection is `SQL_INVALID_HANDLE`. Closing an executed prepared
```

### After (verbatim replacement)

```markdown
  which succeeds), including in the prepared state; during a streamed-output
  phase it is allowed and discards pending outputs, returning its normal code
  (`SQL_SUCCESS` with an open cursor, otherwise `24000`); a stale handle or a
  disconnected connection is `SQL_INVALID_HANDLE`. Closing an executed prepared
```

## 9. SQLFreeStmt

### Before (verbatim)

```markdown
  closing an executed prepared statement
  returns it to the prepared state with its query and IRD restored, while a
  directly executed statement becomes idle. `SQL_UNBIND` succeeds with nothing
  bound; `SQL_RESET_PARAMS` clears every APD parameter binding and resets the
  APD's `SQL_DESC_COUNT` to 0; an unknown option is `SQL_ERROR`/`HY092`.
```

### After (verbatim replacement)

```markdown
  closing an executed prepared statement
  returns it to the prepared state with its query and IRD restored, while a
  directly executed statement becomes idle. During a streamed-output phase
  `SQL_CLOSE`, `SQL_DROP`, and `SQL_UNBIND` are allowed: `SQL_CLOSE` and
  `SQL_DROP` discard pending outputs (`SQL_CLOSE` still succeeds), `SQL_UNBIND`
  leaves the phase active, and `SQL_RESET_PARAMS` is `HY010`. `SQL_UNBIND`
  succeeds with nothing bound; `SQL_RESET_PARAMS` clears every APD parameter
  binding and resets the APD's `SQL_DESC_COUNT` to 0; an unknown option is
  `SQL_ERROR`/`HY092`.
```

## 10. SQLFreeHandle

### Before (verbatim)

```markdown
  environment handle (and logs to stderr). A statement in `SQL_NEED_DATA`
  is `SQL_ERROR`/`HY010` and stays valid so the sequence can continue or be
  cancelled.
```

### After (verbatim replacement)

```markdown
  environment handle (and logs to stderr). A statement in `SQL_NEED_DATA`
  is `SQL_ERROR`/`HY010` and stays valid so the sequence can continue or be
  cancelled; during a streamed-output phase the free is allowed and discards
  pending outputs.
```

## 11. SQLDisconnect

### Before (verbatim)

```markdown
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request. The `disconnect`
```

### After (verbatim replacement)

```markdown
  returns `SQL_INVALID_HANDLE`. A statement in `SQL_NEED_DATA` on the
  connection is `SQL_ERROR`/`HY010` before any request; a statement in a
  streamed-output phase does not block it and its pending outputs are discarded.
  The `disconnect`
```

## Apply checklist (main session)

1. Apply each replacement above to `.claude/rules/odbc-behavior.md`.
2. No wire or sidecar behavior moves: kind 8/16 reuse wire
   `input_output_type` 2/4 and the existing `output_parameters` reply, and the
   host owns the streamed-output state machine.
3. The matching `docs/deferred/open.md` entry
   (`DEF-2026-12-02-output-parameters-and-data-at-execution`) is removed and
   the archive entry is marked resolved by this task.
