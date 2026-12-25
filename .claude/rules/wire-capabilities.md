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

## Wire capabilities and authentication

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
