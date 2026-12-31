# wire-results rule drift — applyable proposal

- Target: `.claude/rules/wire-results.md:44-50,57-58`
- Status: open (operator-applied).
- Finding: V7 in `docs/wire/agreed-findings.md`.
- Why: the scroll sentence names `PrepareRequest` where the proto carries
  `static_cursor`/`row_limit` on `ExecuteRequest`; the diagnostics list omits
  three fields and does not state the `EnumerateResponse` exception.

## `.claude/rules/wire-results.md:44-50` — before (verbatim)

```markdown
- Multi-record diagnostics are additive: `Diagnostic { sql_state = 1,
  native_error = 2, message = 3, row_number = 4, column_number = 5,
  class_origin = 6 }` (`proto/diagnostic.proto`) rides as `repeated Diagnostic
  diagnostics` on every sql_state-bearing reply: `OperationResponse = 12`,
  `AttributeResponse = 8`, `CancelResponse = 6`, `DescribeParamResponse = 5`,
  `GetInfoResponse = 6`, `AuthConfigResponse = 7`, and `RefreshAuthResponse =
  4` (the `connect` reply is an `OperationResponse`). The legacy
```

## `.claude/rules/wire-results.md:44-50` — after

```markdown
- Multi-record diagnostics are additive: `Diagnostic { sql_state = 1,
  native_error = 2, message = 3, row_number = 4, column_number = 5,
  class_origin = 6 }` (`proto/diagnostic.proto`) rides as `repeated Diagnostic
  diagnostics` on every sql_state-bearing reply: `OperationResponse = 12`,
  `AttributeResponse = 8`, `CancelResponse = 6`, `DescribeParamResponse = 5`,
  `GetInfoResponse = 6`, `AuthConfigResponse = 7`, `RefreshAuthResponse = 4`,
  `BrowseConnectResponse = 6`, `ParameterRowResult = 7`, and `BulkRowResult =
  4` (the `connect` reply is an `OperationResponse`; `EnumerateResponse` has
  `sql_state = 3` but no `diagnostics` field). The legacy
```

## `.claude/rules/wire-results.md:57-58` — before (verbatim)

```markdown
- Scrollable cursors are additive: `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`,
```

## `.claude/rules/wire-results.md:57-58` — after

```markdown
- Scrollable cursors are additive: `ExecuteRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`,
```

## Verification

- `proto/statement.proto:15-19` (`PrepareRequest`) has only `connection_id`,
  `statement_id`, and `query`; `proto/statement.proto:77-87` (`ExecuteRequest`)
  carries `static_cursor = 5` and `row_limit = 6`; `proto/statement.proto:89-100`
  (`ExecDirectRequest`) carries `static_cursor = 6` and `row_limit = 7`.
- `proto/connection.proto:88-95` (`BrowseConnectResponse`) has
  `repeated Diagnostic diagnostics = 6`.
- `proto/driver.proto:238-246` (`ParameterRowResult`) has
  `repeated Diagnostic diagnostics = 7`.
- `proto/statement.proto:173-180` (`BulkRowResult`) has
  `repeated Diagnostic diagnostics = 4`.
- `proto/driver.proto:278-285` (`EnumerateResponse`) has `sql_state = 3` and no
  `diagnostics` field; the rule now states that exception.
- The other listed fields match the proto: `OperationResponse = 12`
  (`proto/driver.proto:260`), `AttributeResponse = 8`
  (`proto/driver.proto:219`), `CancelResponse = 6` (`proto/driver.proto:175`),
  `DescribeParamResponse = 5` (`proto/statement.proto:35`), `GetInfoResponse =
  6` (`proto/connection.proto:53`), `AuthConfigResponse = 7`
  (`proto/auth.proto:131`), `RefreshAuthResponse = 4` (`proto/auth.proto:207`).
