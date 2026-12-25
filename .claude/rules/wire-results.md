---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "crates/flex-odbc-server/**"
  - "crates/flex-odbc-server/**/*"
  - "samples/**"
  - "samples/**/*"
---

## Wire results, diagnostics, and SQL text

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
- `Column` carries optional per-column detail metadata in `ColumnDetail detail = 7`:
  the thirteen proto3 `optional` fields `type_name = 1`, `local_type_name = 2`,
  `base_catalog_name = 3`, `base_schema_name = 4`, `base_table_name = 5`,
  `base_column_name = 6`, `updatable = 7`, `searchable = 8`,
  `case_sensitive = 9`, `auto_unique_value = 10`, `fixed_prec_scale = 11`,
  `unsigned = 12`, and `num_prec_radix = 13` (ADR 0033). The message and every
  field are additive with no `PROTOCOL_VERSION` bump: an absent `detail` or an
  absent field takes the host's current derived fallback, a present value is
  reported verbatim by `SQLColAttribute`/`SQLGetDescField` (no cross-validation
  against `type_code`), and a present empty string is a value, not an absence.
  `base_table_name` supplies both `SQL_DESC_TABLE_NAME` and
  `SQL_DESC_BASE_TABLE_NAME`; `local_type_name` falls back to the supplied
  `type_name`, then the host `type_name(type_code)`. A present `updatable`
  outside 0/1/2, `searchable` outside 0/1/2/3, or `num_prec_radix` outside
  0/2/10 is a malformed reply (`HY000`) that rejects the whole result; strings
  and booleans have no malformed case. `SQLDescribeCol`/`SQLGetDescRec` do not
  expose detail fields. The mock sidecar's default replies omit `detail`.
- Multi-record diagnostics are additive: `Diagnostic { sql_state = 1,
  native_error = 2, message = 3, row_number = 4, column_number = 5,
  class_origin = 6 }` (`proto/diagnostic.proto`) rides as `repeated Diagnostic
  diagnostics` on every sql_state-bearing reply: `OperationResponse = 12`,
  `AttributeResponse = 8`, `CancelResponse = 6`, `DescribeParamResponse = 5`,
  `GetInfoResponse = 6`, `AuthConfigResponse = 7`, and `RefreshAuthResponse =
  4` (the `connect` reply is an `OperationResponse`). The legacy
  `sql_state`/`error_message` stay the single-record fallback: when
  `diagnostics` is non-empty it replaces that fallback and is appended in list
  order; when empty the fallback is used. `class_origin` empty means derive
  host-side; `row_number`/`column_number` 0 mean not associated. The host caps
  the retained records at `MAX_RECORDS = 16`, evicting the oldest, and a
  `push` never downgrades an existing `SQL_ERROR` to `SQL_SUCCESS_WITH_INFO`.
- Scrollable cursors are additive: `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`,
  `bookmark` (the 1-based `SQL_FETCH_BOOKMARK` row; 0 means not a bookmark
  fetch), and `bookmark_offset` (the sidecar positions at
  `bookmark + bookmark_offset`), `Page` carries `first_row`/`row_count`, and
  `Row` carries `bookmark` (the row's 1-based snapshot position; 0 means no
  bookmark). The host asks for a static snapshot only when the sidecar
  advertised `supports_static_cursor`; a bookmark fetch or read additionally
  requires `supports_bookmarks`.
- Positioned updates are capability-gated: `Request.set_pos = 42` carries
  `SetPosRequest { connection_id, statement_id, row_number (1-based absolute
  row), operation, lock_type, repeated SetPosValue { column, value } }` and is
  sent only when the sidecar advertised `supports_set_pos`; `SQL_POSITION`
  never crosses the wire. The reply is an `OperationResponse`: a REFRESH
  carries a one-row `Page`, UPDATE and DELETE carry `affected_rows = 1`, and
  the sidecar mutates its static snapshot in place (a deleted row is
  tombstoned so a later REFRESH of it is `HY109`).
- SQL text is normalized host-side before it reaches the wire by the
  connection's `SqlDialect` profile (`tsql` default; `postgres` and `ansi`
  are registered profiles, stage-1 pass-through with no rewrites):
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/developer/sidecar-guide.md` §5b, not the application's
  original text. `HelloResponse.supports_raw_sql = 17` is the sidecar opt-out:
  when advertised, the host sends the application text unchanged (no rewrites,
  no translator) while still validating encoding (ANSI entrypoints decode
  `CP_ACP` once with `MB_ERR_INVALID_CHARS` and post `SQL_ERROR`/`22018` on
  invalid input with no request; wide wire entrypoints convert with
  `String::from_utf16` and post `SQL_ERROR`/`22018` on a lone surrogate with no
  request). Absent/false (the proto3 default) means normalized; field 12 stays
  reserved; there is no `PROTOCOL_VERSION` bump. `SQLNativeSql`/`SQLNativeSqlW`
  return the text the host would put on the wire in both modes;
  `SQLNativeSqlW` stays host-local and preserves lone surrogates. The
  `SqlDialect` driver key, with a connection-string/DSN override, selects the
  profile; an unknown value is a configuration error (`SQL_ERROR`/`IM001` on
  connect with no request). `SQLNumParams` counts `?` markers with the
  connection profile's preserved-construct rules. Normalized and raw SQL stay
  a UTF-8 `string`. For the `tsql` profile, text the normalizer does not
  recognize is forwarded unchanged; a `[` starts a bracketed identifier only
  when the immediately preceding code unit is start-of-input, whitespace, or
  one of `( , . ; + - * / % = < > ! & | ^ ~ { } :`; otherwise it is a subscript
  and passes through unchanged (non-T-SQL profiles treat `[` as ordinary
  text); recursive rewrites are capped at `MAX_ESCAPE_DEPTH` (64): the
  outermost 64 apply and the 65th and deeper pass through verbatim; the TOP
  rewrite is disqualified by a top-level `OFFSET`, `FETCH`, `LIMIT`, or a
  second top-level `TOP` (and by a top-level `;`, `UNION`/`EXCEPT`/`INTERSECT`,
  `OPTION`, or `FOR`).
