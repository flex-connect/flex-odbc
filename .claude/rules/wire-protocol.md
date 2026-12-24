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
  `more_results = 41`, the capability-gated `set_pos = 42`, the setup engine's
  capability-gated `enumerate = 43`, the capability-gated `browse_connect =
  47`, the statement
  entries `prepare = 18`, `execute = 19`, `exec_direct = 20`, `fetch = 21`, and
  `free_stmt = 22`, and the out-of-band `cancel = 30` control entry. The host
  sends every envelope entry today: the lifecycle
  entries, `prepare`, `execute`, `exec_direct`, `fetch`, `free_stmt`, `connect`,
  `disconnect`, `get_info`, the catalog requests, `describe_param`, the auth
  exchange (`auth_config`, `refresh_auth`), the attribute pass-through
  (`set_attribute`, `get_attribute`), `free_cursor`, `more_results`, `set_pos`
  (only when the sidecar advertised `supports_set_pos`; `SQL_POSITION` never
  crosses the wire), `enumerate` (only from the setup engine's explicit
  probe, when the sidecar advertised `supports_enumeration`), and
  `browse_connect` (only when the sidecar advertised
  `supports_browse_connect`).
  The catalog requests (`GetTablesRequest` through
  `GetSpecialColumnsRequest`) carry their filter strings as
  proto3 `optional` fields, so presence distinguishes the application's null
  pointer from a valid zero-length filter, plus `max_rows` and `max_bytes` for
  the first page;
  the reply is the existing `OperationResponse` `Result`/`Page` and later pages
  use `fetch`. `DescribeParamRequest` names the statement and a 1-based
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
  means the batch is exhausted. The response
  carries `hello = 10`, `operation = 11`, `get_info = 12`,
  `describe_param = 13`, `auth_config = 14`, `refresh_auth = 15`,
  `attribute = 16`, `enumerate = 17`, `browse_connect = 18`, and `cancel = 30`.
  `OperationResponse.result` carries `Result`/`Column`
  metadata and `OperationResponse.page` carries a bounded `Page`/`Row`/`Cell`
  batch with `has_more`. A `Cell` is `{ null = 1; reserved 2, 3; value = 4 }`:
  `null` is explicit, and a non-NULL cell carries a typed `Value` (integer,
  decimal, double, bit, text, timestamp, or binary). The variant must belong to
  the SQL type family named by the column's `type_code`; a mismatch or malformed
  value is a protocol error (`SQL_ERROR`/`HY000`). Fields 2 (`indicator`) and 3
  (raw bytes) are reserved; field 3 must not be reused because `bytes` and a
  nested message share wire type 2, so an old decoder could silently read a
  typed value as text. Bulk reads are host-driven: every page-carrying request
  (`ExecuteRequest`, `ExecDirectRequest`, `FetchRequest`, `MoreResultsRequest`,
  and the ten catalog requests) carries `max_rows` and `max_bytes`; the host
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
- `SQL_USER_NAME` forwarding is negotiated by capability, not a protocol
  version bump: `HelloResponse.supports_user_name = 24` says the sidecar
  answers `get_info` InfoType 47 with the connection's database user as a text
  value (ADR 0037). The host sends InfoType 47 only when the bit is true; a
  sidecar that does not advertise it never receives the request and the host
  returns the empty-string default. A sidecar that advertises it answers every
  connected InfoType 47 with `success = true` and `text` (never `HYC00`); the
  host maps any failure reply through the reply and caches only a successful
  text value per connection.
- Output parameters, bookmarks, and positioned updates are additive
  capabilities, negotiated in `HelloRequest`/`HelloResponse` without a
  protocol-version bump: `supports_output_parameters = 8`,
  `supports_bookmarks = 10`, and `supports_set_pos = 11`. A sidecar that
  advertises `supports_output_parameters` returns
  `OperationResponse.output_parameters = 11` as
  `repeated OutputParameter { number, value }` after a successful execute
  (absent records mean no returned value); an output-capable binding against a
  sidecar that did not advertise it is `HYC00` before any request.
  `supports_bookmarks` (with `supports_static_cursor`) enables bookmark fetches
  and reads of `Row.bookmark`; `supports_set_pos` enables `SetPosRequest`
  (below). A sidecar that advertises none of them never receives the
  direction-bearing parameter, a bookmark fetch, or a set-pos call.
- Wide decimals are negotiated by capability, not a version bump:
  `DecimalValue.unscaled_be = 3` is the same unscaled value as a signed
  two's-complement big-endian integer in minimal length (no redundant leading
  `0x00` for a non-negative value, no redundant leading `0xFF` for a negative
  value; zero is the empty byte string and field 3 is absent). When non-empty
  it is authoritative; when empty or absent the reader falls back to
  `unscaled`. The receiver accepts any length whose value fits `i128` after
  stripping redundant sign extension; a value outside `i128` is a protocol
  error (`SQL_ERROR`/`HY000`). `HelloResponse.supports_wide_decimal = 16` says
  the sidecar reads and writes `unscaled_be`; the host emits `unscaled_be` only
  when the sidecar advertised it, and a host value that does not fit `i64` sent
  to a sidecar without the capability is `SQL_ERROR`/`22003` (never truncated).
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
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, `supports_integrated_auth` (field 9 in both
  directions), and `supports_certificate_auth` (field 14 in both directions),
  alongside `supports_cancel` and `supports_static_cursor`. The host sends
  `ConnectRequest.auth = 3` only when the sidecar advertised material support,
  it sends `auth_config = 35` only when the sidecar advertised config support,
  and it sends `refresh_auth = 37` only when both peers advertised
  `supports_auth_refresh`. `AuthMaterial.integrated = 7` carries only
  `IntegratedAuth { bool allow_ui = 1 }`; it is the highest-precedence inferred
  family (`Trusted_Connection` or `Integrated Security` truthy) and the host
  sends it only when the sidecar advertises both `supports_auth_material` and
  `supports_integrated_auth`. The sidecar owns the SSPI exchange: no token,
  user name, or credential crosses the wire, and `allow_ui` is the host's
  consent policy (`false` for `SQLConnect` and `SQL_DRIVER_NOPROMPT`, `true`
  for the prompting modes). A cancelled sidecar prompt is `OperationStatus =
  NO_DATA` (host `SQL_NO_DATA`). `AUTH_METHOD_INTEGRATED = 7` may appear in
  `auth_config`. `AuthMaterial.certificate = 8` carries only a
  `StoreCertificate` thumbprint or a `FileCertificate` sidecar-local path with
  an optional `CertificatePassword`; the host sends it only when the sidecar
  advertises both `supports_auth_material` and `supports_certificate_auth`.
  `AUTH_METHOD_CERTIFICATE = 8` may appear in `auth_config`. The private key
  never crosses the wire. A sidecar that advertises none of the bits never
  receives the exchange, the refresh, or the material.
- The connection string on the wire is redacted (ADR 0009 decision 9):
  `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, and `CertificatePassword` segment
  always, and `PWD`, `ApiKey`, and `AccessToken` when `ConnectRequest.auth` is
  present (the credential then crosses only as structured material); a dropped
  pair removes its key, `=`, value, and its own trailing `;`, while every other
  pair and bare segment keeps its original text, order, and separator. The
  `OutConnectionString` echo is independent of the wire redaction: it replaces
  every supplied `OAuth2AccessToken`, `OAuth2RefreshToken`,
  `OAuth2ClientSecret`, and `CertificatePassword` value with `***` (key names
  and separators unchanged), and when the completed string contains `SAVEFILE`
  it instead omits each secret-valued keyword (`PWD`, `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every
  keyword the resolved driver's setup schema marks secret). The connection
  string is never logged.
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
  disconnect; the environment handshake is bounded by a fixed 30-second host
  constant. The host attaches the remaining deadline to the outgoing call as
  the gRPC `grpc-timeout` metadata (whole milliseconds, clamped to at least
  1 ms); the server does not parse `grpc-timeout` as its own deadline — tonic's
  `GrpcTimeout` layer enforces it — and the server's only per-call deadline is
  `ServerConfig::call_timeout` (zero disables it). The server keeps its data
  slot busy until the handler returns, so a concurrent data call is `HY010`
  even after a cancel or a dropped client RPC answers the caller early. A
  missed deadline cancels only that RPC and keeps the session usable;
  `08001`/`08S01` are reserved for channel, authentication, protocol, or
  malformed-reply failures (ADR 0007 §3).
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
- Enumeration is negotiated by capability, not a protocol version bump:
  `HelloRequest.supports_enumeration = 12` says the host can send a probe and
  `HelloResponse.supports_enumeration = 15` says the sidecar answers one. The
  host sends `enumerate = 43` (`EnumerateRequest { connection_id, scope,
  max_items }`) only when the sidecar advertised the bit, and only from the
  setup engine's explicit probe, never from the connect path, rendering, or
  save. `max_items` bounds the reply (`0` means the host default, 1,024) and
  `truncated` says more names exist; there is no paging. `EnumerateResponse
  { supported, success, sql_state, error_message, names, truncated }`
  (`enumerate = 17`) answers one scope: `supported = false` is a normal
  per-scope refusal and `success = false` is a failed attempt. Names are unique
  in case-insensitive ascending order and the host preserves that order
  (dropping exact duplicates and capping at `max_items`, setting `truncated`
  when it drops any). A sidecar that does not advertise the bit never receives
  a probe.
- Browse connection sequences are negotiated by capability, not a protocol
  version bump: `HelloRequest.supports_browse_connect = 19` says the host can
  send the browse request and `HelloResponse.supports_browse_connect = 26` says
  the sidecar serves an iterative browse sequence. `Request.browse_connect =
  47` carries `BrowseConnectRequest { connection_id, in_connection_string }`;
  the reply is `BrowseConnectResponse { success, sql_state, error_message,
  complete, out_connection_string, diagnostics }` (`browse_connect = 18`). The
  host sends it only when the sidecar advertised the response bit; without the
  bit `SQLBrowseConnect`/`SQLBrowseConnectW` return `HYC00` before any browse
  request while remaining exported and reported supported by `SQLGetFunctions`.
  The first valid call binds a sidecar connection with `alloc_connect` (plus
  the recorded pre-connect attribute replay) and sends the merged DSN/explicit
  browse string; continuation calls reuse the same `connection_id` and send no
  additional `alloc_connect`. A `success = false` reply maps through its
  diagnostics (reply records when non-empty, else the `sql_state`/`error_message`
  fallback), terminates the sequence, releases the sidecar binding, and writes
  no output string. `success = true, complete = false` returns `SQL_NEED_DATA`
  and carries the next browse result string; `success = true, complete = true`
  connects the DBC and carries the completed connection string. A malformed
  or unexpected reply is `HY000`. A sidecar that does not advertise the bit
  never receives `browse_connect`.
- There is no separate disconnect frame: every operation is carried in the
  envelope, and an empty message is a protocol error.
- Protobuf `string` fields are UTF-8. ANSI ODBC entrypoints receive characters
  in the active code page; use `platform::decode_ansi`/`encode_ansi` (`CP_ACP`)
  instead of assuming UTF-8.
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
