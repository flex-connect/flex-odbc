---
paths:
  - "proto/**"
  - "proto/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-proto/**"
  - "crates/flex-odbc-proto/**/*"
  - "samples/**"
  - "samples/**/*"
  - "test-harness/**"
  - "test-harness/**/*"
---

## Wire protocol

- The wire format is protocol version 1 over TLS gRPC: the
  `Request`/`Response` envelope (`protocol_version`, `request_id`, and a
  `oneof` body) is the message of the unary `Sidecar.Call` RPC. There is no
  frame prefix and no separate protocol stream. Every call carries
  `authorization: Bearer` metadata, including `cancel`. The client and server
  bound each message at 64 MiB (`MAX_MESSAGE_SIZE`), checked before allocation
  and again on the encoded request.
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
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`, and
  `supports_auth_refresh` (alongside `supports_cancel` and
  `supports_static_cursor`), the host sends `ConnectRequest.auth = 3` only when
  the sidecar advertised material support, it sends `auth_config = 35` only
  when the sidecar advertised config support, and it sends `refresh_auth = 37`
  only when both peers advertised `supports_auth_refresh`. A sidecar that
  advertises none of them never receives the exchange, the refresh, or the
  material.
- Authentication material carries only bare per-connection values: the host
  sends `ApiKey` (with an optional `ApiKeyName`), `AccessToken`, or a literal
  `OAuth2AccessToken`; a literal `OAuth2RefreshToken` stays host-side and never
  crosses the wire. The sidecar owns API-key placement, so `ApiKeyAuth` is
  `{ name = 1, value = 2 }` (`name` may be empty, which means the sidecar's
  configured default), it has no `location` field, and the `ApiKeyLocation`
  enum is removed. A connection string that still sets a removed credential key
  (a file/env key, `BearerToken`, or `ApiKeyLocation`) is `IM001`: a file/env
  key's diagnostic names the replacement, and `ApiKeyLocation`'s states that
  the sidecar owns placement.
- Scrollable cursors are additive: `PrepareRequest`/`ExecDirectRequest` carry
  `static_cursor` and `row_limit`, `FetchRequest` carries `start_row`, and
  `Page` carries `first_row`/`row_count`. The host asks for a static snapshot
  only when the sidecar advertised `supports_static_cursor`.
- One sidecar server per ODBC environment. `SQLAllocHandle(ENV)` opens one TLS
  gRPC channel and runs the `hello` handshake and `alloc_env`;
  `SQLFreeHandle(ENV)` runs `free_env` and closes the channel. Connections under
  the environment share the channel, so data requests serialize through one
  transport. This serialization is a host choice, not a Driver Manager
  requirement; the DM permits out-of-band `SQLCancel` (ADR 0002).
- Data dispatch is ordered: one data request is outstanding per environment.
  The host routes each response by the echoed `request_id`, so completion order
  does not matter and a response whose request already gave up is dropped. Each
  request carries its own deadline derived from the ODBC attribute that governs
  it (`None` waits without a deadline): `SQL_ATTR_LOGIN_TIMEOUT` for connect and
  authentication, `SQL_ATTR_QUERY_TIMEOUT` for query operations, and
  `SQL_ATTR_CONNECTION_TIMEOUT` for catalog and information calls; the
  environment handshake is bounded by a fixed 30-second host constant. A missed
  deadline cancels only that RPC and keeps the session usable; `08001`/`08S01`
  are reserved for channel, authentication, protocol, or malformed-reply
  failures (ADR 0007 §3).
- Cancellation is negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_cancel` says the host can send a cancel and
  `HelloResponse.supports_cancel` says the sidecar can process one. A
  `cancel = 30` call carries `CancelRequest { target_request_id }` and its reply
  carries `CancelResponse { target_request_id, accepted, success, sql_state,
  error_message }`. The host sends it only when the sidecar advertised support,
  out of band without taking the data round-trip slot, and waits for the reply
  under the deadline of the operation it targets. At most one cancel control
  request is outstanding; a concurrent cancel is an advisory success and sends
  no request. A cancel transport failure or missed acknowledgement is `08001`;
  the transport abandons the in-flight calls but keeps the session usable, and a
  cancelled original call reports `HY008`.
- There is no separate disconnect frame: every operation is carried in the
  envelope, and an empty message is a protocol error.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- SQL text is normalized host-side before it reaches the wire:
  `ExecDirectRequest.query` and `PrepareRequest.query` carry the normalized
  ANSI subset in `docs/sidecar-guide.md` §5b, not the application's original
  text. There is no capability negotiation; `HelloResponse` field 12 (the
  former `supports_normalized_sql`) is reserved. `SQLNativeSql` returns that
  same normalized text host-locally, and text the normalizer does not
  recognize is forwarded unchanged. Normalized SQL stays a UTF-8 `string`:
  ANSI entrypoints normalize decoded `CP_ACP` characters, and wide entrypoints
  preserve lone surrogates.
- A starter declares its gaps in `HelloResponse.unimplemented_functions`. The
  harness skips only a declared function whose call returns `HYC00`/`IM001`,
  never attributes a host-generated `HYC00` to a backend, and fails an
  undeclared `HYC00` even under `--allow-unsupported`. The mock and Java
  declare nothing and reject the flag (ADR 0015).
- The gRPC channel is the only protocol path; sidecars must log to stderr, not
  stdout.
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
- The Rust and C# samples are CSV-backed: they read `customers.csv` and
  `orders.csv` from the directory named by `FLEX_ODBC_SAMPLE_DATA` at startup
  and fail with a stderr message and non-zero exit if it is unset, missing, or
  malformed. The Java sample ships H2 by default and loads the same CSV
  fixture to seed it.
  `test-harness` sets the variable for every sidecar it spawns. The harness
  `--queries` tier drives execute → fetch → `SQLGetData` for
  `query_baselines::query_cases()` and compares the rows with
  `expected/query-baselines.json`. The function replay (`--replay`) and the
  query tier are the golden suite: the same scenarios run against the mock in
  `test-harness/tests` and against the samples here.
