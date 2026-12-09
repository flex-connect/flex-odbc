# gRPC client authentication and endpoint validation (Phase 7)

Task: `7-grpc-client-auth`. Branch: `feat/grpc-client-auth`.
Frozen contract for the coder; the architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `odbc-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The normative sources are ADR 0008 (property keys, material
shapes, endpoint rules, SQLSTATE mapping, secret handling), ADR 0007 §4–§5
(trust boundary, one channel per environment), and ADR 0002 §2/§4 (deadline and
transport SQLSTATEs). The oracle is the host tests below.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no export-table change. `PROTOCOL_VERSION = 1`,
`proto/*.proto`, `sdk/src/ipc/frame.rs`, and `sdk/src/ipc/pipe.rs` do not
change. There are no server-side changes.

## Scope

- In scope: the seven authentication keys and the endpoint grammar in
  `sdk/src/config.rs`; material resolution and endpoint classification at
  `SQLAllocHandle(ENV)`; the TLS/mTLS/bearer-token client in
  `sdk/src/ipc/grpc.rs`; authentication on the first call (`hello`) before any
  session exists; `08001`/`08S01` mapping; channel close on
  `SQLFreeHandle(ENV)`; secret redaction and best-effort zeroization.
- Out of scope: server SDKs and listener configuration
  (`7-grpc-server-sdk-*`); provisioning, rotation, encrypted keys, the Windows
  certificate store; authorization policy and audit; a second transport,
  plaintext mode, `insecure`/skip-verify, or an anonymous fallback; reconnect
  or pooling; per-environment multiplexing.

## Frozen design

### 1. Property keys and applicability

All seven keys are property-file only, in the existing dotted namespace, and
resolved with the same empty-value rule as `transport.type` (an empty value
counts as absent).

| Key | Constant | Shape |
|---|---|---|
| `transport.tls.ca` | `PROPERTY_TRANSPORT_TLS_CA` | PEM trust roots file |
| `transport.tls.cert` | `PROPERTY_TRANSPORT_TLS_CERT` | PEM client chain file |
| `transport.tls.key` | `PROPERTY_TRANSPORT_TLS_KEY` | PEM client key file |
| `transport.tls.server_name` | `PROPERTY_TRANSPORT_TLS_SERVER_NAME` | DNS name or IP literal |
| `transport.token` | `PROPERTY_TRANSPORT_TOKEN` | literal token |
| `transport.token.file` | `PROPERTY_TRANSPORT_TOKEN_FILE` | token file path |
| `transport.token.env` | `PROPERTY_TRANSPORT_TOKEN_ENV` | environment variable name |

- Under `transport.type=pipe` (or absent), any non-empty auth key is
  `InapplicableTransportProperty` → `IM001`, exactly as `transport.endpoint`
  is today. Empty values under `pipe` are ignored.
- Under `transport.type=grpc`, the keys are accepted. No key is required by
  parsing itself; credential requirements are applied at allocation (§3).
- `transport.tls.cert` and `transport.tls.key` must be set together. One
  without the other is a configuration error → `IM001`.
- There is no key that disables verification, selects a cipher or ALPN, or
  configures a minimum TLS version, and none may be added.

### 2. Endpoint grammar and classification

`TransportEndpoint::parse` runs in `DriverConfig::parse` for every `grpc`
configuration, so a syntactically invalid endpoint is `IM001` with no I/O. The
grammar is `scheme://host[:port]`:

- Scheme is `https` (case-insensitive); every other scheme, including `grpc`,
  `http`, `http+unix`, or a bare `host:port`, is rejected.
- No userinfo, query, or fragment. A trailing `/` is the empty path and is
  accepted; any other path is rejected.
- IPv6 literals are bracketed (`[::1]`); an unbracketed IPv6 literal is
  rejected. The port defaults to 443 and, when present, must be `1..=65535`.
- An empty host is rejected. The unspecified addresses `0.0.0.0` and `::`, and
  multicast addresses (IPv4 `224.0.0.0/4`, IPv6 `ff00::/8`), are rejected at
  parse.
- A DNS host is otherwise resolved at allocation, not parse. `localhost` is
  special: its resolution decides the credential rule (§3).

Classification happens at `SQLAllocHandle(ENV)` in a pure helper so the
mixed-resolution rule is unit-testable:

```
classify(host, resolved: &[IpAddr]) -> { loopback: bool, pinned: Option<IpAddr> }
```

- An IP literal is loopback iff it is in `127.0.0.0/8` or is `::1`.
- `localhost` is loopback iff it resolves to at least one address and **every**
  resolved address is loopback; one non-loopback address makes it remote.
- Any other DNS name is remote.
- For a loopback `localhost`, the connect target is the first resolved address
  (IP-pinned), so a hosts-file or DNS override cannot change the address the
  channel uses after the rule was applied. The server name for verification and
  SNI defaults to `localhost`. A resolution failure or an empty address set is
  `IM001` (the credential rule cannot be decided).
- For an IP literal, the connect target is that literal; the default server
  name is the IP (rustls `ServerName::IpAddress`, so no SNI).
- For a remote DNS name, the connect target is the name and tonic resolves it.
  A DNS answer that later points at loopback cannot downgrade because the
  remote rule (mTLS) was already applied.
- `transport.tls.server_name` replaces the verification/SNI name in every
  case. A DNS name is sent as SNI; an IP-literal override is only the
  verification target (no SNI). It never changes the connect target.

### 3. Credential applicability and token precedence

Applied at `SQLAllocHandle(ENV)` after classification; every violation is a
configuration error → `IM001` (never `08001`).

- **Remote**: client certificate plus key (mTLS) is required. A bearer token is
  optional and never substitutes for mTLS.
- **Loopback**: mTLS **or** a bearer token is required; both may be present.
  An anonymous loopback configuration is rejected.
- **Loopback token source**: only `transport.token.file` is accepted.
  `transport.token.env` and the literal `transport.token` are inapplicable on a
  loopback endpoint → `IM001`, **even when** a higher-precedence file is also
  configured (applicability is checked per key before precedence).
- Token precedence, highest first: `transport.token.file`,
  `transport.token.env`, `transport.token`. Only the highest-precedence key
  with a non-empty value is resolved; lower keys are ignored and not validated.
- No fall-through: if the selected source cannot yield a token (unreadable or
  empty file; unset, empty, or non-Unicode variable), allocation fails
  `IM001`. A typo must not silently select a lower source.

### 4. Material resolution, paths, and base directory

Material is read once at `SQLAllocHandle(ENV)`; there is no reload, rotation,
renegotiation, or reconnect.

- A file path is absolute, or relative to the directory of the property file
  that was consulted (`LoadedConfig.path.parent()`). For a registry-only
  configuration that is the DLL directory (`default_config_path().parent()`).
  The process CWD is never the base. No `~` or environment expansion.
- PEM only: trust roots, client chain, and unencrypted private key (PKCS#8,
  PKCS#1, or SEC1). DER, PKCS#12, encrypted keys, and the Windows certificate
  store are not read.
- A `transport.token.file` token is the file's first line with leading and
  trailing ASCII whitespace removed. An empty result is `IM001`.
- `transport.token.env` names a variable read at allocation; unset, empty, or
  non-Unicode is `IM001`. `transport.token` is the literal value.
- The resolved token must be a legal gRPC metadata value: non-empty and every
  byte visible ASCII (`0x20..=0x7E`) or HTAB. Otherwise `IM001`, naming the
  key, never the value.
- An unreadable file is `IM001` (unlike the top-level configuration `Io`
  variant, `NotFound` on auth material is **not** `IM002`). A malformed PEM is
  `IM001`.

### 5. Secret handling

- Introduce `Secret<T>` (new `sdk/src/secret.rs`): redacted `Debug`
  (`Secret(***)`), no `Display`, and best-effort zeroization on drop for
  `Secret<String>` / `Secret<Vec<u8>>` via the `zeroize` crate. `Clone` is
  allowed so a caller can own a copy; every copy zeroizes on drop.
- `DriverConfig`'s derived `Debug` must not print the token; its new auth
  fields use `Secret` where needed. No error message, log, or diagnostic
  prints the token, key bytes, PEM contents, or the `authorization` header.
- Paths are not secrets and may appear in configuration errors. A malformed
  value is reported as malformed, never echoed.
- The gRPC status of an authentication rejection is **not** copied into a
  diagnostic; map it to a fixed message (§8).

### 6. Config types and errors

New surface in `sdk/src/config.rs` (or a small non-feature-gated
`sdk/src/transport.rs` module it uses; place by domain, not per function):

- `TransportEndpoint { scheme, host: EndpointHost, port, .. }` with
  `EndpointHost::{Ip(IpAddr), Name(String)}`, parse, `Display`, `Eq`.
  `DriverConfig.transport_endpoint` becomes `Option<TransportEndpoint>`.
- Raw auth keys on `DriverConfig`, e.g. `grpc_auth: GrpcAuthKeys { ca, cert,
  key, server_name, token_file, token_env, token: Option<Secret<String>> }`.
  Empty for `Pipe`. Redacted `Debug`.
- A feature-neutral plan built at allocation:
  `DriverConfig::grpc_client_plan(&self, base: &Path) -> Result<GrpcClientPlan,
  ConfigError>`, where `GrpcClientPlan` holds the classified connect target
  (`uri_host`, `port`, `server_name`, `loopback`), optional PEM bytes for CA,
  cert, and key (`Secret<Vec<u8>>`), and an optional resolved token
  (`Secret<String>`). It contains no tonic types.
- New `ConfigError` variants, all classified `IM001` in the exhaustive
  `sql_state` match: invalid endpoint, incomplete TLS identity pair, invalid
  server name, loopback credential required, remote mTLS required,
  inapplicable loopback token source, unreadable/empty material file, empty
  token file, unset token environment, invalid token value, invalid TLS
  material. Messages name the key, source, or path; never the secret.

### 7. gRPC client construction (`sdk/src/ipc/grpc.rs`)

- `GrpcTransport::connect(plan: &GrpcClientPlan) -> Result<Self, SidecarError>`.
  `Sidecar::connect_grpc(plan, timeout)` and
  `SessionSupervisor::grpc(plan, session)` take the plan.
- Build a `tonic::transport::ClientTlsConfig` for every connection; there is
  no plaintext production path.
  - `transport.tls.ca` present: `Certificate::from_pem` with exactly those
    roots (the system store is not also consulted).
  - Absent: the Windows system trust store (tonic `tls-roots` /
    `with_native_roots()`); a failure to load it is a configuration error
    (`IM001`).
  - mTLS: `Identity::from_pem(cert, key)` on the same config.
  - `transport.tls.server_name`: `domain_name(..)`; the IP-literal case must
    resolve to `ServerName::IpAddress` (no SNI).
  - The endpoint URI is `https://<connect-host>:<port>`; for a pinned
    `localhost` the host is the resolved loopback address and the default
    server name is `localhost`.
- Validate the PEM bytes with `rustls-pemfile` before handing them to tonic, so
  a malformed file is `IM001`, not a later handshake failure. The
  certificate/private-key pair is also checked locally at allocation
  (`7-grpc-auth-material-hardening`): a mismatch is `IM001`, never a handshake
  `08001`.
- Build the token metadata value once at connect:
  `authorization: Bearer <token>`. Insert it on **every** unary call in
  `run_call`, so the out-of-band cancel call carries it too. It never enters a
  `Request`/`Response` field.
- The 1 s `CONNECT_TIMEOUT` and 64 MiB message bounds stay unchanged. TLS
  handshake and client-certificate presentation happen inside the eager
  `Endpoint::connect()`; a handshake, trust, or hostname failure is an
  establish failure.
- Return `SidecarError::Config(ConfigError)` for local material defects and
  `SidecarError::Connect(IpcError)` for a failed channel/handshake. Do not
  include peer-supplied text in a `Config` message.

### 8. Authentication before the handshake; SQLSTATE mapping

- The token accompanies `hello`; the server validates TLS, the client
  certificate, and the token before dispatching it. No `hello`/`alloc_env` is
  processed on an unauthenticated channel. The host cannot skip the first
  authenticated call.
- `map_status`: `Code::Unauthenticated` and `Code::PermissionDenied` map to a
  new `IpcError::Unauthenticated` whose `Display` is a fixed summary
  ("the sidecar rejected the client credentials"). Both are fatal
  (`is_fatal`), so the session is marked dead and later calls fail fast.
- Add `IpcError::is_auth_failure()`. Every call site that posts `08001` for a
  transport error after `alloc_env` succeeded uses `08S01` when
  `is_auth_failure()`, and keeps `08001` otherwise. At minimum:
  `alloc_connect` in `odbc/ffi/allocation.rs`, `set_env_attr` in
  `odbc/ffi/env.rs`, and `connect_forwarded` in `odbc/ffi/connection.rs`.
  Statement/data call sites already post `08S01`. The cancel path keeps ADR
  0002 §4's outcome (`CancelOutcome::Transport` → `08001`) but the rejected
  session is dead.
- Establish-time failures (TLS handshake, untrusted/expired/hostname-mismatched
  server certificate, rejected client certificate, rejected token on the first
  call, unreachable endpoint) report `08001` and leave a **host-only**
  environment with the failure stored for the connect entrypoints:
  `SQLAllocHandle(ENV)` returns `SQL_SUCCESS`, `SQLConnect`/`SQLDriverConnect`
  returns `SQL_ERROR`/`08001`, exactly like an unusable configuration today.
  This is a gRPC-only behavior; a pipe spawn/handshake failure keeps returning
  `SQL_ERROR` with no handle.
- Local configuration defects stay `IM001` on the host-only environment:
  missing required key, unreadable file, malformed PEM, incomplete cert/key
  pair, a loopback-rule violation, or an invalid endpoint.

### 9. `free_env` close, no reconnect, no pooling

- `SQLFreeHandle(ENV)` keeps sending `free_env` and then `shutdown()`.
  For gRPC, shutdown closes the channel and drops the runtime; it joins the
  reader and writer threads and returns. There is no reconnect, pool, or
  shared channel.
- After shutdown the transport is dead and any later request fails fast with
  `IpcError::Closed`. A new environment is the only way to re-establish.
- The channel close must be observable: the test server counts live accepted
  connections and reaches zero within the 2 s bound after
  `SQLFreeHandle(ENV)` returns.

### 10. Feature gating and existing-test compatibility

- All TLS, token, and channel construction stays behind
  `#[cfg(feature = "grpc")]`; the default build compiles no tonic/rustls and
  keeps the host-only `IM001` "not implemented" grpc arm.
- Config parsing, the endpoint grammar, `TransportEndpoint`, the auth keys, and
  `Secret` are **not** feature-gated, so a `grpc` configuration is validated
  syntactically in both builds; the credential/material rules (§3–§4) and
  channel construction run only in the feature build.
- The existing transport/session/sidecar gRPC tests use a plaintext in-process
  server. Add test-only constructors (`GrpcTransport::connect_plaintext`,
  `Sidecar::connect_grpc_plaintext`, or equivalent, under
  `#[cfg(all(test, feature = "grpc"))]`) and switch those tests to them. The
  production constructors never accept plaintext. The end-to-end environment
  test moves to TLS.

### 11. Dependencies

- `zeroize = "1"` (workspace) for `Secret`.
- `flex-odbc-proto`'s `grpc` feature enables tonic's rustls stack and native
  roots: `tonic/tls-ring` (or `tls-aws-lc`) and `tonic/tls-roots`. Confirm the
  exact tonic 0.14 feature names during implementation; the system-root load
  may alternatively use `rustls-native-certs` if `tls-roots` is unavailable.
- `rustls-pemfile = "2"`, optional, enabled by `grpc`, to classify malformed
  PEM as `IM001`.
- Dev-dependency `rcgen` (0.14.x) to mint an in-memory CA, server leaf (SAN
  `localhost` and IP `127.0.0.1`), and client leaf for tests. No checked-in
  private keys.

## Required tests

All waits are bounded (2 s). Config and environment tests run under
`--test-threads=1` because they mutate `FLEX_ODBC_CONFIG`; auth-file tests use
`tempfile`.

### Config parsing (`sdk/src/config.rs`, both builds)

| Test | Contract |
|---|---|
| `each_auth_key_is_inapplicable_to_pipe` | Each of the seven keys, non-empty under `transport.type=pipe`, is `InapplicableTransportProperty`; empty values are accepted. |
| `grpc_endpoint_grammar_accepts_valid_forms` | `https://host`, `https://host:8443`, `https://127.0.0.1:1`, `https://[::1]:443`, and a trailing `/` parse; the default port is 443. |
| `grpc_endpoint_grammar_rejects_invalid_forms` | `grpc://`, `http://`, bare `host:port`, userinfo, path, query, fragment, empty host, port 0 or >65535, `0.0.0.0`, `::`, IPv4/IPv6 multicast, and unbracketed IPv6 are rejected as `IM001`. |
| `tls_cert_and_key_must_be_set_together` | Cert alone and key alone are rejected; both or neither parse. |
| `auth_values_empty_count_as_absent` | Empty values for all seven keys behave as not configured under grpc. |
| `driver_config_debug_redacts_the_token` | A literal token does not appear in `format!("{config:?}")`. |
| `token_precedence_selects_the_highest_source` | With all three sources set, the file is selected; file+literal select the file; env+literal select env. |
| `classify_localhost_requires_exclusively_loopback_addresses` | `classify` returns loopback for `[127.0.0.1, ::1]`, remote for `[127.0.0.1, 192.0.2.1]`, loopback for a `127/8` literal and `::1`, remote for a public literal and other names. |

### Material and credential rules (feature-gated; `config.rs`/`transport.rs`)

| Test | Contract |
|---|---|
| `loopback_requires_a_credential` | A loopback endpoint with neither mTLS nor a token file is `IM001`. |
| `loopback_rejects_env_and_literal_tokens` | `token.env` or a literal token is `IM001` on loopback even when `token.file` is also set and readable; `token.file` alone is accepted. |
| `remote_requires_mutual_tls` | A remote endpoint without cert+key is `IM001`; with them, a token source is optional and env/literal sources are accepted. |
| `token_file_first_line_is_ascii_trimmed` | Leading/trailing ASCII whitespace is removed; the remaining string is the token. |
| `selected_token_source_does_not_fall_through` | An unreadable or empty token file is `IM001` with env and literal set; an unset/empty env variable is `IM001` with a literal set. |
| `relative_material_paths_resolve_against_the_config_directory` | A relative CA/token path resolves against `LoadedConfig.path.parent()`, not the CWD. |
| `malformed_pem_is_im001` | Invalid CA/cert/key PEM is a configuration error classified `IM001`, with the path but not the contents in the message. |

### Transport authentication (feature-gated; `sdk/src/ipc/grpc.rs`)

| Test | Contract |
|---|---|
| `token_is_sent_on_every_call_including_cancel` | A TLS server records the `authorization` metadata; `hello` and an out-of-band cancel both carry `Bearer <token>`. |
| `tls_with_configured_ca_and_server_name_opens_a_channel` | A self-signed server cert trusted by `transport.tls.ca` connects; an endpoint IP with `transport.tls.server_name=localhost` verifies via the override. |
| `untrusted_or_mismatched_server_certificate_is_an_establish_failure` | Without the CA (or with a hostname mismatch and no override) connect fails as an establish `SidecarError::Connect`, never a session. |
| `mutual_tls_presents_the_client_certificate` | A server requiring a client CA accepts the configured cert/key; omitting them fails the handshake. |
| `mid_session_authentication_rejection_is_fatal` | A server rejecting a later call with `Unauthenticated`/`PermissionDenied` returns `IpcError::Unauthenticated`, marks the session dead, and a later send fails fast. |
| `channel_closes_on_shutdown` | After `Sidecar::shutdown`, the server's live-connection count reaches zero within the bound and a later request is `IpcError::Closed`. |

### End-to-end environment (`sdk/src/odbc/ffi/env.rs`, feature-gated)

| Test | Contract |
|---|---|
| `grpc_tls_config_connects_and_installs_the_sidecar` | Rewrite the existing test with a TLS server, `transport.tls.ca`, and (loopback) a `transport.token.file`: the environment installs a sidecar, `free_env` reaches the server, and the channel closes. |
| `rejected_first_call_leaves_a_host_only_env_with_08001` | A server rejects `hello` with `Unauthenticated`: `SQLAllocHandle(ENV)` is `SQL_SUCCESS`, no sidecar is installed, and the stored failure is `08001`. The connect entrypoints report that stored failure, so `SQLConnect`/`SQLDriverConnect` is `SQL_ERROR`/`08001`. |
| `mid_session_authentication_rejection_reports_08s01` | A server rejects `connect` with `PermissionDenied` after a successful handshake: `SQLConnect` is `SQL_ERROR`/`08S01`, the environment's session is shut down, and a later call fails fast. |
| `grpc_config_allocates_host_only_env_with_stored_im001` and `grpc_config_connect_reports_stored_im001` | Keep the default-build (`#[cfg(not(feature = "grpc"))]`) `IM001` behavior. |
| `grpc_non_protobuf_protocol_is_rejected_before_grpc_not_implemented` | Stays green in both builds: `protocol.type` is validated before transport construction. |

Note for `rejected_first_call_leaves_a_host_only_env_with_08001`: the stored
failure is `08001` and every connect entrypoint reports the stored failure, so
the connect call is `08001`, not `08S01`. `08S01` applies only once a session
exists (the next row).

## Gate

The default gate is unchanged: `cargo fmt --all -- --check`, `cargo clippy
--workspace --all-targets -- -D warnings`, `.\scripts\test.ps1`. Because the
feature is off by default, also run once on the branch with PowerShell:

```
cargo test -q -p flex-odbc --features grpc --lib -- --test-threads=1
cargo clippy -q -p flex-odbc --features grpc --all-targets -- -D warnings
```

The default build must compile no tonic/rustls, and every existing pipe
conformance, replay, and query tier must stay green. Record both feature
results in the handoff.

## Deferred / risks

- Certificate/private-key mismatch is detected locally at allocation and is
  `IM001` since `7-grpc-auth-material-hardening`; the earlier establish-time
  `08001` deviation is closed.
- Encrypted private keys, PKCS#12, and the Windows certificate store are
  deferred by ADR 0008 decision 9.
- Server SDKs must enforce the matching credential rules; a server that accepts
  an unauthenticated call violates ADR 0008 but is out of this task's scope.
- If tonic 0.14's `domain_name` cannot express an IP-literal override as
  `ServerName::IpAddress`, the coder must report the API gap rather than weaken
  verification.
