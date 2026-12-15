# Wire-protocol `SQL_NULLABLE_UNKNOWN` rule — applyable proposal

- Target: `.claude/rules/wire-protocol.md` (the path-scoped wire-protocol rule)
- Status: proposal only, not applied. The task forbids writes under `.claude/`;
  a main session applies it.
- Scope: one inserted bullet. No other rule text changes; do not reflow or
  renumber the surrounding bullets.

## Apply step

In `.claude/rules/wire-protocol.md`, find the bullet that begins
"The envelope carries `hello`, `alloc_env`, ..." (the bullet that contains
"`OperationResponse.result` carries `Result`/`Column` metadata and
`OperationResponse.page` carries a bounded `Page`/`Row`/`Cell` batch with
`has_more`"). Insert the bullet below immediately after that bullet, before the
bullet that begins "- Authentication material crosses the wire only by
capability:".

## Exact text to insert

```markdown
- `Column` carries an optional ODBC nullability: `optional int32 nullability = 6`
  is `SQL_NO_NULLS` (0), `SQL_NULLABLE` (1), or `SQL_NULLABLE_UNKNOWN` (2), the
  same three values `ParameterMetadata.nullable` carries. The field is additive
  with no `PROTOCOL_VERSION` bump: when it is absent the host derives
  `SQL_NO_NULLS`/`SQL_NULLABLE` from the legacy `bool nullable = 5`, so every
  sidecar and captured column keeps its current meaning. A present value
  outside 0/1/2 is a malformed reply (`HY000`). A sidecar that sets it keeps
  `nullable` consistent (`true` iff the value is 1), so an older host never
  reports a nullable column as not nullable; for `SQL_NULLABLE_UNKNOWN` it sets
  `nullable = false` as the legacy best effort.
```

## Before (verbatim, for context)

The bullet above the insertion point is unchanged:

```markdown
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, `describe_param = 26`,
  `get_primary_keys = 27`, `get_foreign_keys = 28`, `get_statistics = 29`,
  `get_procedures = 31`, `get_procedure_columns = 32`,
  `get_table_privileges = 33`, `get_column_privileges = 34`,
  `auth_config = 35`, `get_special_columns = 36`, `refresh_auth = 37`,
  `set_attribute = 38`, `get_attribute = 39`, `free_cursor = 40`,
  `more_results = 41`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, and `more_results`.
  The catalog requests (`GetTablesRequest` through
  `GetSpecialColumnsRequest`) carry their filter strings as
  proto3 `optional` fields, so presence distinguishes the application's null
  pointer from a valid zero-length filter, plus `max_rows` for the first page;
  the reply is the existing `OperationResponse` `Result`/`Page` and later pages
  use `fetch`. `DescribeParamRequest` names the statement and a 1-based
  parameter number; the reply is `describe_param = 13` carrying
  `success`/`sql_state`/`error_message` and, on success, one
  `ParameterMetadata { data_type, column_size, decimal_digits, nullable }`. The
  sidecar that parses markers reports the record; a sidecar that does not
  answers `HYC00`. `ExecDirectRequest.parameters` and
  `ExecuteRequest.parameters` carry the current APD bindings as
  `repeated Parameter { number, sql_type, value }`: `number` is the 1-based
  `SQLBindParameter` number, `sql_type` the application's `ParameterType`, and
  `value` a `Cell` whose variant must belong to that SQL type's family
  (ADR 0004). The host snapshots the APD at execution and omits unbound
  numbers; a sidecar that counts markers may reject a count mismatch with
  `07002`. `SetAttributeRequest` and `GetAttributeRequest` carry an
  `AttributeScope`, the `connection_id`, the `statement_id` (statement scope
  only), and the raw ODBC `SQL_ATTR_*` identifier; a set also carries the
  application's `ValuePtr` as `integer` (the raw pointer/`SQLULEN`/
  `SQLUINTEGER` zero-extended), `text` (the UTF-8 form of a character-valued
  attribute), or `null`, and the sidecar owns validation, storage, and
  read-back (ADR 0012). `FreeCursorRequest { connection_id, statement_id }`
  releases the active-cursor slot, pending page, catalog cursor, and static
  snapshot while preserving prepared text, retained direct-execute text, and
  attributes; the reply is an `OperationResponse`. `MoreResultsRequest
  { connection_id, statement_id, max_rows }` advances the batch the sidecar
  keyed by `(connection_id, statement_id)`; its reply is an
  `OperationResponse` in which a result set carries `result` plus its first
  bounded `page`, a row-count-only result carries `affected_rows` (or
  `affected_rows_unavailable`) with no result or page, and `status = NO_DATA`
  means the batch is exhausted. The response
  carries `hello = 10`, `operation = 11`, `get_info = 12`,
  `describe_param = 13`, `auth_config = 14`, `refresh_auth = 15`,
  `attribute = 16`, and `cancel = 30`.
  `OperationResponse.result` carries `Result`/`Column`
  metadata and `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell`
  batch with `has_more`. A `Cell` is `{ null = 1; reserved 2, 3; value = 4 }`:
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, or binary). The variant must belong to
  the SQL type family named by the column's `type_code`; a mismatch or malformed
  value is a protocol error (`SQL_ERROR`/`HY000`). Fields 2 (`indicator`) and 3
  (raw bytes) are reserved; field 3 must not be reused because `bytes` and a
  nested message share wire type 2, so an old decoder could silently read a
  typed value as text. Bulk reads are host-driven: `ExecDirectRequest.max_rows`
  and `FetchRequest.max_rows` carry the host's page size (`PAGE_SIZE`, 100 rows
  in `sdk/src/odbc/mod.rs`), and a page is requested only when the buffered one
  reports `has_more`.
```

## After (verbatim, for context)

The bullet below the insertion point is unchanged:

```markdown
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`, and
  `supports_auth_refresh` (alongside `supports_cancel` and
  `supports_static_cursor`), the host sends `ConnectRequest.auth = 3` only when
  the sidecar advertised material support, it sends `auth_config = 35` only
  when the sidecar advertised config support, and it sends `refresh_auth = 37`
  only when both peers advertised `supports_auth_refresh`. A sidecar that
  advertises none of them never receives the exchange, the refresh, or the
  material.
```

## Verification

- `proto/result.proto` `Column` carries fields 1-5 today: `name = 1`,
  `type_code = 2`, `column_size = 3`, `decimal_digits = 4`, `nullable = 5`;
  field 6 is free.
- `proto/statement.proto` `ParameterMetadata.nullable = 4` is an `int32`
  documented as `SQL_NO_NULLS`, `SQL_NULLABLE`, or `SQL_NULLABLE_UNKNOWN`, the
  precedent the inserted rule cites.
- `sdk/src/odbc/ffi/statement.rs:859-879` (`parameter_metadata`) is the host
  tri-state validation: a nullability outside the three values returns `None`,
  which the caller maps to a malformed reply (`HY000`).
- `sdk/src/odbc/descriptor.rs:369-375` currently derives `SQL_DESC_NULLABLE`
  from the bool `self.column.nullable` (1 or 0); the frozen contract changes it
  to the tri-state.
- `sdk/src/odbc/ffi/statement.rs:3999-4008` currently writes `SQL_NULLABLE` or
  `SQL_NO_NULLS` to `NullablePtr` from the bool; the frozen contract reads the
  IRD value instead.
- The Java sample collapses unknown nullability today:
  `H2Backend.deriveSchema` (`samples/java-sample/src/main/java/dev/flexconnect/
  odbc/backend/H2Backend.java`, around line 378) maps
  `meta.isNullable(index) != ResultSetMetaData.columnNoNulls` into the boolean
  `ColumnSpec.nullable` (`.../model/ColumnSpec.java:9`), and
  `ResultProjection.toColumn` (`.../view/ResultProjection.java:24-32`) sets only
  `Column.setNullable(spec.nullable())`, so `columnNullableUnknown` becomes
  "nullable".
- `docs/test-specs/phase-1/sql-describe-col.md` is the frozen contract: its
  "SQL_NULLABLE_UNKNOWN carriage (this fixture)" section fixes the wire shape,
  the derivation/validation rule, the IRD tri-state, the four readers, the
  sidecar mapping, and the implementation-slice test plan.

# Behavior-rule `SQL_NULLABLE_UNKNOWN` proposal — applyable proposal

- Target: `.claude/rules/odbc-behavior.md`, the `SQLDescribeCol` bullet.
- Status: proposal only, not applied. The task forbids writes under `.claude/`;
  a main session applies it.
- Scope: the nullability sentence of that one bullet. No other rule text
  changes.

## Apply step

In `.claude/rules/odbc-behavior.md`, in the `SQLDescribeCol` bullet, replace:

```markdown
  `decimal_digits`/`nullable` to `ColumnName`/`NameLengthPtr`, `DataTypePtr`,
  `ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` (`SQL_NO_NULLS` 0 /
  `SQL_NULLABLE` 1). A statement that is neither prepared nor executed, or
```

with:

```markdown
  `decimal_digits`/`nullability` to `ColumnName`/`NameLengthPtr`, `DataTypePtr`,
  `ColumnSizePtr`, `DecimalDigitsPtr`, and `NullablePtr` (the IRD tri-state:
  `SQL_NO_NULLS` 0, `SQL_NULLABLE` 1, or `SQL_NULLABLE_UNKNOWN` 2; an absent
  wire `Column.nullability` derives 0/1 from the legacy `nullable` bool). A
  statement that is neither prepared nor executed, or
```

The `SQLColAttribute`, `SQLGetDescField`, and `SQLGetDescRec` bullets name no
nullability value, so they need no change; the shared IRD field covers them.
