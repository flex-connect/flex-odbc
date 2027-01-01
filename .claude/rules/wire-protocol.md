---
paths:
  - "proto/driver.proto"
  - "proto/service.proto"
  - "proto/env.proto"
  - "proto/connection.proto"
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
  `more_results = 41`, the capability-gated `set_pos = 42`, the setup engine's
  capability-gated `enumerate = 43`, the capability-gated `get_type_info = 44`,
  the capability-gated `end_tran = 45`, the capability-gated `bulk = 46`, the
  capability-gated `browse_connect = 47`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, `more_results`, `set_pos`
  (only when the sidecar advertised `supports_set_pos`; a plain `SQL_POSITION`
  with `SQL_LOCK_NO_CHANGE` stays host-local, while a lock-changing
  `SQL_POSITION` with `SQL_LOCK_EXCLUSIVE` or `SQL_LOCK_UNLOCK` crosses as
  `SET_POS_OPERATION_POSITION`), `enumerate` (only from the setup engine's
  explicit probe, when the sidecar advertised `supports_enumeration`),
  `get_type_info` (only when the sidecar advertised `supports_type_info`),
  `end_tran` (only when the sidecar advertised `supports_transactions` and the
  host autocommit mirror is not `On`), `bulk` (only when the sidecar advertised
  `supports_bulk_operations` with `supports_static_cursor`; writes also need
  `supports_set_pos`, by-bookmark operations also need `supports_bookmarks`),
  and `browse_connect` (only when the sidecar advertised
  `supports_browse_connect`).
  The catalog requests (`GetTablesRequest` through
  `GetSpecialColumnsRequest`) carry their filter strings as
  proto3 `optional` fields, so presence distinguishes the application's null
  pointer from a valid zero-length filter, plus `max_rows` and `max_bytes` for
  the first page;
  the reply is the existing `OperationResponse` `Result`/`Page` and later pages
  use `fetch`. `GetTypeInfoRequest { connection_id, statement_id, data_type,
  max_rows, max_bytes }` carries the application's `DataType` unchanged (the
  host does not apply `is_valid_sql_type` on this path); its reply is the
  existing `OperationResponse` `Result`/`Page` and later pages use `fetch`.
  `DescribeParamRequest` names the statement and a 1-based
  parameter number; the reply is `describe_param = 13` carrying
  `success`/`sql_state`/`error_message` and, on success, one
  `ParameterMetadata { data_type, column_size, decimal_digits, nullable }`. The
  sidecar that parses markers reports the record; a sidecar that does not
  answers `HYC00`. `ExecDirectRequest.parameters` and
  `ExecuteRequest.parameters` carry the current APD bindings as
  `repeated Parameter { number, sql_type, value, input_output_type }`:
  `number` is the 1-based
  `SQLBindParameter` number, `sql_type` the application's `ParameterType`, and
  `value` a `Cell` whose variant must belong to that SQL type's family
  (ADR 0004). `input_output_type` is the ODBC InputOutputType: absent/`0` is
  `SQL_PARAM_INPUT`, `2` is `SQL_PARAM_INPUT_OUTPUT`, and `4` is
  `SQL_PARAM_OUTPUT`; an output-only parameter carries the direction and no
  input value, and it does not take part in `?` substitution. Data-at-execution
  adds no frame: the host assembles the chunks from `SQLParamData`/`SQLPutData`
  and sends the assembled value in the same list when the final `SQLParamData`
  executes. The host snapshots the APD at execution and omits unbound
  numbers; the host rejects a fewer-bound-than-markers count mismatch with
  `07002` before the request (every distinct APD parameter number counts,
  including data-at-execution and output-only bindings), and a sidecar that
  counts markers may reject the remaining ordering or greater-than count
  mismatches with `07002`. `SetAttributeRequest` and `GetAttributeRequest` carry an
  `AttributeScope`, the `connection_id`, the `statement_id` (statement scope
  only), and the raw ODBC `SQL_ATTR_*` identifier; a set also carries the
  application's `ValuePtr` as `integer` (the raw pointer/`SQLULEN`/
  `SQLUINTEGER` zero-extended), `text` (the UTF-8 form of a character-valued
  attribute), or `null`, and the sidecar owns validation, storage, and
  read-back (ADR 0012). `FreeCursorRequest { connection_id, statement_id }`
  releases the active-cursor slot, pending page, catalog cursor, and static
  snapshot while preserving prepared text, retained direct-execute text, and
  attributes; the reply is an `OperationResponse`. `MoreResultsRequest
  { connection_id, statement_id, max_rows, max_bytes }` advances the batch the
  sidecar keyed by `(connection_id, statement_id)`; its reply is an
  `OperationResponse` in which a result set carries `result` plus its first
  bounded `page`, a row-count-only result carries `affected_rows` (or
  `affected_rows_unavailable`) with no result or page, and `status = NO_DATA`
  means the batch is exhausted. `EndTranRequest { connection_id, operation }`
  carries `EndTranOperation` `END_TRAN_OPERATION_UNSPECIFIED = 0`,
  `END_TRAN_OPERATION_COMMIT = 1`, `END_TRAN_OPERATION_ROLLBACK = 2`; the reply
  is an `OperationResponse`. `BulkRequest { connection_id, statement_id,
  operation, repeated BulkRow rows }` carries `BulkOperation`
  `BULK_OPERATION_ADD`/`UPDATE_BY_BOOKMARK`/`DELETE_BY_BOOKMARK`/
  `FETCH_BY_BOOKMARK`/`REFRESH_ROWS`/`UPDATE_ROWS`/`DELETE_ROWS` and `BulkRow
  { bookmark, row_number, values }` (bookmark the 1-based snapshot position for
  by-bookmark operations, row_number the 1-based absolute snapshot row for
  multirow `SQLSetPos`, values the bound column values for
  ADD/UPDATE_BY_BOOKMARK/UPDATE_ROWS); the reply is an `OperationResponse` with
  `bulk_rows = 14` as `repeated BulkRowResult { success, sql_state,
  error_message, diagnostics, row, bookmark }` in request order. The response
  carries `hello = 10`, `operation = 11`, `get_info = 12`,
  `describe_param = 13`, `auth_config = 14`, `refresh_auth = 15`,
  `attribute = 16`, `enumerate = 17`, `browse_connect = 18`, and `cancel = 30`.
  `HelloResponse.get_info_values = 21` is `repeated GetInfoValue { uint32
  info_type = 1; oneof value { string text = 2; uint64 number = 3; } }`;
  `info_type` is the numeric ODBC InfoType id and the oneof arm is required
  (`text: ""` and `number: 0` are valid).
  `BrowseConnectRequest { connection_id, in_connection_string, auth }` and
  `BrowseConnectResponse { success, sql_state, error_message, complete,
  out_connection_string, diagnostics }` carry the browse sequence (`auth = 3`
  is authoritative when present). `CancelRequest { target_request_id }` and
  `CancelResponse { target_request_id, accepted, success, sql_state,
  error_message }` carry the out-of-band cancel.
  `OperationResponse.result` carries `Result`/`Column`
  metadata and `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell`
  batch with `has_more`. A `Cell` is `{ null = 1; reserved 2, 3; value = 4 }`:
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, date, time, or binary). The variant must belong to
  the SQL type family named by the column's `type_code`; a mismatch or malformed
  value is a protocol error (`SQL_ERROR`/`HY000`). Fields 2 (`indicator`) and 3
  (raw bytes) are reserved; field 3 must not be reused because `bytes` and a
  nested message share wire type 2, so an old decoder could silently read a
  typed value as text. Bulk reads are host-driven: every page-carrying request
  (`ExecuteRequest`, `ExecDirectRequest`, `FetchRequest`, `MoreResultsRequest`,
  `GetTypeInfoRequest`, and the ten catalog requests) carries `max_rows` and
  `max_bytes`; the host
  sends `max_rows = clamp(max(SQL_ATTR_ROW_ARRAY_SIZE, PAGE_SIZE), 1,
  PROTOCOL_MAX_ROWS)` (`PAGE_SIZE` 500 in `sdk/src/odbc/mod.rs`) and
  `max_bytes = HOST_PAGE_BYTES` (4,194,304), and a page is requested only when
  the buffered one reports `has_more`. Protocol constants in
  `crates/flex-odbc-proto`: `PROTOCOL_DEFAULT_MAX_ROWS = 500` (the page size
  when `max_rows = 0`), `PROTOCOL_MAX_ROWS = 10_000` (a larger `max_rows` is
  clamped, not an error), and `PROTOCOL_DEFAULT_MAX_BYTES = 0` (no byte limit
  when absent/zero). The sidecar stops a page at whichever bound comes first —
  the row count or the encoded `Page` length — always including at least one
  row when the result has one, and sets `has_more` when rows remain; a row
  larger than `max_bytes` alone is a one-row page, and `max_bytes = 0` disables
  the byte stop. The host reserves the envelope and query overhead in the
  parameter budget: it caps parameter bytes at `MAX_MESSAGE_SIZE -
  skeleton.encoded_len()` and checks the final `Request::encoded_len() <=
  MAX_MESSAGE_SIZE` before enqueue; a host-built oversize request is a
  per-request `SQL_ERROR`/`HY000` and never marks the transport dead. A reply
  that fails to decode because it exceeds `MAX_MESSAGE_SIZE` is a per-request
  `SQL_ERROR`/`HY000` and leaves the session usable; any other malformed reply
  stays fatal.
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
  authentication, `SQL_ATTR_QUERY_TIMEOUT` for query operations and catalog
  functions, and `SQL_ATTR_CONNECTION_TIMEOUT` for information calls
  (`SQLGetInfo`), `SQLDescribeParam`, connection attribute pass-through, and
  disconnect; the initial environment handshake, `set_env_attr` at
  `SQLSetEnvAttr`, `alloc_connect` at `SQLAllocHandle(DBC)`, and `free_env`
  are bounded by a fixed 30-second host constant, and a reopen handshake runs
  under the caller's ODBC deadline. The host attaches the remaining deadline to the outgoing call as
  the gRPC `grpc-timeout` metadata (whole milliseconds, clamped to at least
  1 ms); the server does not parse `grpc-timeout` as its own deadline — tonic's
  `GrpcTimeout` layer enforces it — and the server's only per-call deadline is
  `ServerConfig::call_timeout` (default zero, disabled; an operator may set a
  positive value). There is no host transport backstop: an ODBC attribute of
  `0` waits without a deadline, and keepalive detects a dead peer (ADR 0044).
  The server keeps its data
  slot busy until the handler returns, so a concurrent data call is `HY010`
  even after a cancel or a dropped client RPC answers the caller early. A
  missed deadline cancels only that RPC and keeps the session usable;
  `08001`/`08S01` are reserved for channel, authentication, protocol, or
  malformed-reply failures (ADR 0007 §3).
- There is no separate disconnect frame: every operation is carried in the
  envelope, and an empty message is a protocol error.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- A starter declares its gaps in `HelloResponse.unimplemented_functions`. The
  harness skips only a declared function whose call returns `HYC00`/`IM001`,
  never attributes a host-generated `HYC00` to a backend, and fails an
  undeclared `HYC00` even under `--allow-unsupported`. The mock and Java
  declare nothing and reject the flag (ADR 0015).
- The gRPC channel is the only protocol path; sidecars must log to stderr, not
  stdout.
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row, auth, diagnostic), all in package
  `dev.flexconnect.odbc`. Every implementation generates its bindings at build
  time and none are checked in: Rust via `crates/flex-odbc-proto/build.rs`, C#
  via `Grpc.Tools`, Java via `protobuf-maven-plugin`.
- Run the proto schema compatibility guard with
  `PROTO_COMPAT_BASE=main; cargo test -q -p flex-odbc-proto --test schema_compat`.
  The gate sets `PROTO_COMPAT_BASE` to the merge base and CI sets `origin/main`;
  without the variable the test prints a skip note and passes.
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
