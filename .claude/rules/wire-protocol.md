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

- The wire format is protocol version 1: a 4-byte **little-endian** length,
  then a `Request`/`Response` envelope (`protocol_version`, `request_id`, and a
  `oneof` body). 64 MiB maximum, checked before allocation.
- The envelope carries `hello`, `alloc_env`, `free_env`, `set_env_attr`,
  `alloc_connect`, `connect`, `disconnect`, `free_connect`, `get_info = 23`,
  `get_tables = 24`, `get_columns = 25`, `describe_param = 26`,
  `get_primary_keys = 27`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, `get_tables`, `get_columns`, `describe_param`, and
  `get_primary_keys`.
  `GetTablesRequest`, `GetColumnsRequest`, and `GetPrimaryKeysRequest` carry
  their filter strings as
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
  `07002`. The response
  carries `hello = 10`, `operation = 11`, `get_info = 12`,
  `describe_param = 13`, and `cancel = 30`.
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
- One sidecar process per ODBC environment. It is spawned during
  `SQLAllocHandle(ENV)`, the host runs a `hello` handshake and `alloc_env`, and
  `SQLFreeHandle(ENV)` runs `free_env` and reaps it. Connections under the
  environment share the process, so data requests serialize through one
  transport. This serialization is a host choice, not a Driver Manager
  requirement; the DM permits out-of-band `SQLCancel` (ADR 0002).
- Data dispatch is ordered: one data request is outstanding per environment and
  the sidecar answers in order. `request_id` is echoed and validated. A reader
  thread owns stdout and dispatches each response by `request_id`; a writer
  thread owns stdin and is the only writer, so frames stay atomic and FIFO (a
  short mutex there only orders the in-flight publish with the enqueue). Every
  cross-process request has a response deadline
  from `ipc.timeout.ms` (default 30000, `0` disables); on expiry the host kills
  and reaps the sidecar, records the transport-failure SQLSTATE (`08001` while
  establishing, `08S01` mid-operation), and later calls fail without blocking
  (ADR 0002). Cancellation is negotiated by capability, not a protocol version
  bump: `HelloRequest.supports_cancel` says the host can send a cancel frame and
  `HelloResponse.supports_cancel` says the sidecar can process one. A
  `cancel = 30` frame carries `CancelRequest { target_request_id }` and its reply
  carries `CancelResponse { target_request_id, accepted, success, sql_state,
  error_message }`. The host sends it only when the sidecar advertised support,
  out of band without taking the data round-trip slot, and waits for the reply
  under the same `ipc.timeout.ms` deadline. At most one cancel control request is
  outstanding; a concurrent cancel is an advisory success and writes no frame.
  A dedicated writer thread owns the pipe write half and receives encoded
  frames from an unbounded channel, so a frame write is bounded by the same
  deadline: on expiry the child is killed, which closes the pipe and unblocks
  the writer. The writer thread is the only writer, so frames stay atomic and
  FIFO.
- There is no empty-frame disconnect: every operation is carried in the
  envelope, and a zero-length frame is a protocol error.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
- stdout is the protocol stream; sidecars must log to stderr only.
- The schema is the flat `proto/*.proto` set: `driver.proto` holds the
  versioned envelope and the other files hold domain messages (env, connection,
  statement, result, page, row), all in package `dev.flexconnect.odbc`. Every
  implementation generates its bindings at build time and none are checked in:
  Rust via `crates/flex-odbc-proto/build.rs`, C# via `Grpc.Tools`, Java via
  `protobuf-maven-plugin`.
- The three samples are CSV-backed: they read `customers.csv` and `orders.csv`
  from the directory named by `FLEX_ODBC_SAMPLE_DATA` at startup and fail with
  a stderr message and non-zero exit if it is unset, missing, or malformed.
  `test-harness` sets the variable for every sidecar it spawns. The harness
  `--queries` tier drives execute → fetch → `SQLGetData` for
  `query_baselines::query_cases()` and compares the rows with
  `expected/query-baselines.json`. The function replay (`--replay`) and the
  query tier are the golden suite: the same scenarios run against the mock in
  `test-harness/tests` and against the samples here.
