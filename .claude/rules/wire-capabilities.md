---
paths:
  - "proto/auth.proto"
  - "proto/driver.proto"
  - "proto/connection.proto"
  - "sdk/src/sidecar.rs"
  - "crates/flex-odbc-server/**"
  - "crates/flex-odbc-server/**/*"
  - "samples/**"
  - "samples/**/*"
---

## Wire capabilities and authentication

- `SQL_USER_NAME` forwarding is negotiated by capability, not a protocol
  version bump: `HelloResponse.supports_user_name = 24` says the sidecar
  answers `get_info` InfoType 47 with the connection's database user as text
  (ADR 0037). The host sends InfoType 47 only when the bit is true; without it
  the sidecar never receives the request and the host returns the empty-string
  default. An advertising sidecar answers every connected InfoType 47 with
  `success = true` and `text` (never `HYC00`); the host maps any failure reply
  through the reply and caches only a successful text value per connection.
- Output parameters, bookmarks, and positioned updates are additive
  capabilities, negotiated in `HelloRequest`/`HelloResponse` without a
  protocol-version bump: `supports_output_parameters = 8`,
  `supports_bookmarks = 10`, and `supports_set_pos = 11`. An advertising
  sidecar returns `OperationResponse.output_parameters = 11` as
  `repeated OutputParameter { number, value }` after a successful execute
  (absent records mean no returned value); an output-capable binding against a
  sidecar without it is `HYC00` before any request. `supports_bookmarks` (with
  `supports_static_cursor`) enables bookmark fetches and reads of
  `Row.bookmark`; `supports_set_pos` enables `SetPosRequest` (below). A sidecar
  without them never receives the direction-bearing parameter, a bookmark
  fetch, or a set-pos call.
- Bulk operations and multirow `SQLSetPos` are capability-gated: the host sets
  `HelloRequest.supports_bulk_operations = 18` unconditionally and a sidecar
  serving `BulkRequest` sets `HelloResponse.supports_bulk_operations = 25`
  (ADR 0040). Effective bulk read needs `supports_static_cursor` and the
  response bit; bulk write also needs `supports_set_pos`; by-bookmark
  operations also need `supports_bookmarks`. A whole-request failure is
  top-level `ERROR` with empty `bulk_rows`, a partial failure top-level
  `SUCCESS_WITH_INFO` with per-row records. The host builds the request
  incrementally against the existing parameter budget (stops with `HY000`
  before a row that would exceed 64 MiB). The sidecar bounds the encoded reply
  by `MAX_MESSAGE_SIZE` and returns a whole-request `HY000` with empty
  `bulk_rows` when exceeded. Inserted rows carry bookmark
  `row_count + k`, are bookmark-addressable but not in fetch order, and
  `Page.row_count` and `FetchRequest.bookmark` (`1..=row_count`) are unchanged;
  a later execute sees the base table. The sidecar never receives
  `SQL_ATTR_ROW_OPERATION_PTR`; the host filters ignored rows before building
  the request.
- Wide decimals are negotiated by capability, not a version bump:
  `DecimalValue.unscaled_be = 3` is the same unscaled value as a signed
  two's-complement big-endian integer in minimal length (no redundant leading
  `0x00` for non-negative, no redundant leading `0xFF` for negative; zero is
  the empty byte string and field 3 is absent). When non-empty it is
  authoritative; when empty or absent the reader falls back to `unscaled`. The
  receiver accepts any length whose value fits `i128` after stripping redundant
  sign extension; a value outside `i128` is a protocol error
  (`SQL_ERROR`/`HY000`). `HelloResponse.supports_wide_decimal = 16` says the
  sidecar reads and writes `unscaled_be`; the host emits `unscaled_be` only
  when advertised, and a host value that does not fit `i64` sent without the
  capability is `SQL_ERROR`/`22003` (never truncated).
- Authentication material crosses the wire only by capability: the hello
  exchange negotiates `supports_auth_material`, `supports_auth_config`,
  `supports_auth_refresh`, `supports_integrated_auth` (field 9 both ways), and
  `supports_certificate_auth` (field 14 both ways), alongside `supports_cancel`
  and `supports_static_cursor`. The host sends `ConnectRequest.auth = 3` and
  `BrowseConnectRequest.auth = 3` only with material support, `auth_config =
  35` only with both `supports_auth_material` and `supports_auth_config`, and
  `refresh_auth = 37` only when both peers advertised `supports_auth_refresh`.
  Structured authentication is mandatory (owner decision 2026-12-24): no legacy
  connection-string credential fallback exists, so a sidecar without
  `supports_auth_material` is `IM001` before `auth_config` or `connect` for
  Basic (`UID`/`PWD`), bearer, API key, OAuth2, integrated, and certificate; a
  `UID`-only or anonymous connect carries no secret and may still send the
  redacted connection string. `AuthMaterial.integrated = 7` carries only
  `IntegratedAuth { bool allow_ui = 1 }`; it is the highest-precedence inferred
  family (`Trusted_Connection` or `Integrated Security` truthy) and needs both
  `supports_auth_material` and `supports_integrated_auth`. The sidecar owns the
  SSPI exchange: no token, user name, or credential crosses the wire, and
  `allow_ui` is the host's consent policy (`false` for `SQLConnect` and
  `SQL_DRIVER_NOPROMPT`, `true` for the prompting modes). A cancelled sidecar
  prompt is `OperationStatus = NO_DATA` (host `SQL_NO_DATA`).
  `AUTH_METHOD_INTEGRATED = 7` may appear in `auth_config`.
  `AuthMaterial.certificate = 8` carries only a `StoreCertificate` thumbprint
  or a `FileCertificate` sidecar-local path with an optional
  `CertificatePassword`, and needs both `supports_auth_material` and
  `supports_certificate_auth`; `AUTH_METHOD_CERTIFICATE = 8` may appear in
  `auth_config`; the private key never crosses the wire. A sidecar without any
  of the bits never receives the exchange, the refresh, or the material.
- The connection string on the wire is redacted (ADR 0009 decision 9):
  `wire_connection_string` drops every `OAuth2ClientSecret`,
  `OAuth2RefreshToken`, `OAuth2AccessToken`, `CertificatePassword`, `PWD`,
  `ApiKey`, and `AccessToken` segment always (owner decision 2026-12-24:
  structured authentication is mandatory, so a secret never crosses the wire
  in the connection string); a dropped pair removes its key, `=`, value, and
  its own trailing `;`, while every other pair and bare segment keeps its
  original text, order, and separator. An unparseable connection string is
  inferred Anonymous and sends no auth material; its lenient wire string is
  still redacted, so the secret keys are dropped and the sidecar sees no
  credential. `auth_config`, `connect`, and `browse_connect` all use
  `wire_connection_string`; browse credentials cross only in
  `BrowseConnectRequest.auth = 3`. The `OutConnectionString` echo is
  independent of the wire redaction: it replaces every supplied
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `OAuth2ClientSecret`, and
  `CertificatePassword` value with `***` (key names and separators unchanged),
  and when the completed string contains `SAVEFILE` it instead omits each
  secret-valued keyword (`PWD`, `OAuth2ClientSecret`, `OAuth2AccessToken`,
  `OAuth2RefreshToken`, `ApiKey`, `AccessToken`, and every keyword the resolved
  driver's setup schema marks secret). The connection string is never logged.
- Authentication material carries only bare per-connection values: the host
  sends `ApiKey` (with an optional `ApiKeyName`), `AccessToken`, or a literal
  `OAuth2AccessToken`; a literal `OAuth2RefreshToken` stays host-side and never
  crosses the wire. The sidecar owns API-key placement, so `ApiKeyAuth` is
  `{ name = 1, value = 2 }` (`name` may be empty, meaning the sidecar's
  configured default), it has no `location` field, and the `ApiKeyLocation`
  enum is removed. A connection string that still sets a removed credential key
  (a file/env key, `BearerToken`, or `ApiKeyLocation`) is `IM001`: a file/env
  key's diagnostic names the replacement, and `ApiKeyLocation`'s states that
  the sidecar owns placement.
- Cancellation is capability-negotiated, not a protocol version bump:
  `HelloRequest.supports_cancel` says the host can send a cancel and
  `HelloResponse.supports_cancel` says the sidecar can process one. A
  `cancel = 30` call carries `CancelRequest` and its reply `CancelResponse`.
  The host sends it only with sidecar support, out of band without taking the
  data round-trip slot, and waits for the reply under the target operation's
  deadline. At most one cancel control
  request is outstanding; a concurrent cancel is an advisory success and sends
  no request. A cancel transport failure or missed acknowledgement is `08001`;
  the transport abandons the in-flight calls but keeps the session usable, and a
  cancelled original call reports `HY008`.
- Enumeration is capability-negotiated, not a protocol version bump:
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
  when it drops any). A sidecar without the bit never receives a probe.
- `SQLGetInfo` capability advertisement is negotiated by capability, not a
  protocol version bump: `HelloRequest.supports_get_info_advertisement = 15`
  says the host can read an advertisement and
  `HelloResponse.supports_get_info_advertisement = 20` says the sidecar
  advertises values. The host sets the request bit unconditionally; the
  sidecar populates `HelloResponse.get_info_values = 21` only when it is true,
  and sets the response bit even with an empty list. The host
  reads the list only when the response bit is true and ignores it in full
  when false or absent. Precedence is per-driver ODBCINST
  `SqlGetInfo.<InfoTypeName>` override > hello advertisement > host built-in
  default > connector-side override; `SQL_TXN_CAPABLE` (46) and other
  non-advertisable ids are unchanged.
- `SQL_TXN_CAPABLE` forwarding is negotiated by capability, not a protocol
  version bump: `HelloResponse.supports_txn_capable = 19` says the sidecar
  answers `get_info` InfoType 46 with the connection's true value. The host
  sets no `HelloRequest` bit and sends InfoType 46 only when the connected
  sidecar advertised the bit; absent or false uses the host fallback
  `SQL_TC_NONE` (0) with no request. The reply is a numeric `oneof` value in
  `0..=4` (`SQL_TC_NONE` 0, `SQL_TC_DML` 1, `SQL_TC_ALL` 2, `SQL_TC_DDL_COMMIT`
  3, `SQL_TC_DDL_IGNORE` 4); a text, missing, or out-of-range success value is
  malformed (`HY000`), and a failure reply maps its SQLSTATE (empty becomes
  `HY000`). The first successful reply is cached per connection and cleared on
  disconnect/teardown; a failure or malformed reply caches nothing. A sidecar
  advertises the bit only when it answers InfoType 46 truthfully, and not for a
  non-`SQL_TC_NONE` value until the H2 transaction-policy ADR forwards
  transaction control.
- `SQLGetTypeInfo` is capability-negotiated, not a protocol version bump:
  `HelloRequest.supports_type_info = 13` says the host can send the request and
  `HelloResponse.supports_type_info = 18` says the sidecar serves its own type
  catalog. The host sends `get_type_info = 44` only with the bit; absent or
  false keeps the host-local 18-row fallback with no request.
  `SQL_ALL_TYPES` returns the published types, a valid ODBC type the backend
  does not publish returns the 19 columns with zero rows, and an invalid value
  is a failed reply with `HY004`. The host does not sort, filter, or remap the
  rows. A successful reply clears prepared state; a backend rejection leaves
  the statement unchanged, while a malformed reply, timeout, cancel, transport
  failure, or unexpected reply clears the local prepared/result state.
- Transactions are capability-negotiated, not a protocol version bump:
  `HelloRequest.supports_transactions = 17` says the host can send `end_tran`
  and `HelloResponse.supports_transactions = 23` says the sidecar executes
  transactions (ADR 0036). The host sets the request bit unconditionally and
  treats the response bit as the execution capability alone, independent of
  `HelloResponse.supports_txn_capable = 19` (the `SQL_TXN_CAPABLE` reporting
  gate). The host sends `end_tran = 45` only with the response bit and an
  autocommit mirror other than `On`; without the bit it keeps the
  autocommit-only no-op and refuses `SQL_AUTOCOMMIT_OFF` locally with `HYC00`.
  `end_tran` is a governed operation (governed 27, exempt 11, 38 total). A
  sidecar that advertises the bit must accept `SQL_AUTOCOMMIT_OFF`, answer
  `end_tran` commit/rollback, and answer `25000` on `disconnect` with an
  incomplete transaction while keeping the connection and its attribute store.
- Browse connection sequences are capability-negotiated, not a protocol
  version bump: `HelloRequest.supports_browse_connect = 19` says the host can
  send the browse request and `HelloResponse.supports_browse_connect = 26` says
  the sidecar serves an iterative browse sequence. `Request.browse_connect =
  47` carries `BrowseConnectRequest` (`auth = 3`, authoritative when present,
  additive without a protocol version bump); the reply is
  `BrowseConnectResponse` (`browse_connect = 18`). The host sends it only with
  the response bit; without it `SQLBrowseConnect`/`SQLBrowseConnectW`
  return `HYC00` before any browse request while remaining exported;
  `SQLGetFunctions` reports `SQL_FALSE` for `SQL_API_SQLBROWSECONNECT` in every
  selector when the sidecar does not advertise the bit or lists
  `SQLBrowseConnect` in `unimplemented_functions`. The first valid call binds a
  sidecar connection with `alloc_connect` (plus the recorded pre-connect
  attribute replay); every browse request sends its browse string (the first
  call the merged DSN/explicit string) redacted with `wire_connection_string`
  (all seven secret keys dropped) and, with material support, the structured
  `auth` material under the same family inference and capability gates as
  `connect` (no `auth_config` exchange). Continuation calls
  reuse the same `connection_id` and send no additional `alloc_connect`. A
  `success = false` reply maps through its diagnostics (reply records when
  non-empty, else the `sql_state`/`error_message` fallback), terminates the
  sequence, releases the sidecar binding, and writes no output string.
  `success = true, complete = false` returns `SQL_NEED_DATA` and carries the
  next browse result string; `success = true, complete = true` connects the DBC
  and carries the completed connection string. A malformed or unexpected reply
  is `HY000`. A sidecar without the bit never receives `browse_connect`.
