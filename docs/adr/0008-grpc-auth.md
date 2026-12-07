# ADR 0008: gRPC authentication material and configuration shape

- **Status:** Accepted (design). The host client is landed and the Rust, C#,
  and Java gRPC server SDKs implement the server side; deployment automation
  is queued and not implemented. The deployment and operator guide is
  [docs/grpc-deployment.md](../grpc-deployment.md).
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `7-grpc-auth-adr`)
- **Related:** ADR 0007 (gRPC transport: selector, framing, session fate,
  trust boundary), ADR 0002 §2 (deadline and `08001`/`08S01` transport
  failure), §7 (remote transport needs its own security model), ADR 0001
  (sidecar per environment)
- **Amends:** ADR 0007 decision 4 by fixing the client-side authentication
  material, its property keys, and the endpoint rules. It supplies the
  contract that implements decision 4; it changes no pipe behavior.
- **Wire impact:** none to `proto/*.proto` or `PROTOCOL_VERSION = 1`. A token
  travels as gRPC metadata, not as a `Request` field; TLS and HTTP/2 framing
  are below the envelope.

## Context

ADR 0007 decision 4 fixes the security model for a remote transport: the host
is always the client, there is no anonymous mode, loopback is not a trust
boundary, remote endpoints require TLS 1.2+ and mutual TLS, and a failure to
authenticate is a transport failure. It deliberately does not name the
configuration keys or the exact shapes of the material, because none of that
existed when the transport was designed.

The gap is concrete. `sdk/src/config.rs` validates `transport.type`,
`transport.endpoint`, and `protocol.type`, but knows nothing about certificates
or tokens. `sdk/src/odbc/ffi/env.rs` allocates a host-only environment for a
`grpc` configuration and reports `IM001`; there is no client to authenticate.
The queued `7-grpc-client-auth` task must implement the client, and its brief
forbids inventing key names before this ADR lands.

Scope of this ADR is the **host-side client material and its configuration
shape**: trust roots, client certificate and key, server-name override, bearer
token sources, endpoint scheme rules, local-versus-remote defaults, the
authentication-to-SQLSTATE mapping, and the abort grace period. Server-side
listener configuration, provisioning mechanics, authorization policy, and
audit shipping stay deferred (decision 9).

## Decisions

### 1. Property keys and applicability

All authentication keys live in the same dotted namespace as the existing
transport keys and are **property-file only**, exactly like `transport.type`
and `transport.endpoint` today. They are accepted only when
`transport.type=grpc`; any of them present under `transport.type=pipe` is
`InapplicableTransportProperty` and fails environment allocation as `IM001`,
the rule already applied to a `pipe` configuration that names
`transport.endpoint`.

| Key | Required | Shape |
|---|---|---|
| `transport.tls.ca` | no (system roots when absent) | PEM file of trust roots |
| `transport.tls.cert` | conditional | PEM file, client certificate chain |
| `transport.tls.key` | conditional | PEM file, client private key |
| `transport.tls.server_name` | no | DNS name (verification target; no SNI for an IP literal) |
| `transport.token` | no | literal token string |
| `transport.token.file` | no | file path; first line, ASCII-trimmed, is the token |
| `transport.token.env` | no | environment variable name |

- As with the existing transport keys, an empty value counts as absent.
- A file path is absolute, or relative to the same configuration directory the
  loader uses for `implementation.cmd` (the property file that was consulted,
  or the DLL directory for a registry-only configuration). The process CWD is
  never the base. No environment-variable or `~` expansion is performed.
  (`setup.schema` is deliberately not the model here; the setup engine
  requires it to be absolute.)
- Certificates, keys, and trust roots are **PEM only** in v1. DER, PKCS#12,
  and the Windows certificate store are not read.
- Every endpoint is `https`, so TLS material applies to loopback and remote
  alike; there is no plaintext mode in which TLS keys would be inapplicable.
- There is no `transport.tls.insecure`, no skip-verify flag, no cipher or ALPN
  override, and no configurable minimum TLS version. ADR 0007 already rejects
  unauthenticated TLS; a key that disables verification is not part of the
  surface and must not be added by the client-auth task.

### 2. Server authentication and mutual TLS

- `transport.endpoint` always uses `https` with TLS 1.2 or later, with TLS 1.3
  preferred. There is no plaintext mode, for loopback or remote.
- When `transport.tls.ca` is set, the server certificate chain is validated
  against exactly those roots; the system store is not also consulted. When it
  is absent, the Windows system trust store is used. The key selects the root
  set; it does not add to it.
- The server certificate must be valid for the endpoint host, or for
  `transport.tls.server_name` when that override is set. The override changes
  the name used for SNI and verification; it does not weaken verification.
  It exists for an endpoint reached by IP, a load balancer alias, or a local
  listener whose certificate names a host the client does not otherwise use.
  A DNS name is sent as SNI; an IP-literal override is only the verification
  target (RFC 6066 does not carry an IP in SNI).
- Mutual TLS is configured by `transport.tls.cert` plus `transport.tls.key`,
  which must be set together. One without the other is a configuration error
  (`IM001`). The certificate file is the client chain, leaf first; the key is
  an unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1). Encrypted keys and
  passphrases are deferred (decision 9).
- **Remote (non-loopback) endpoints require mutual TLS.** The client
  certificate is the host's identity; a bearer token does not substitute for
  it. A token may be configured in addition, but the server still requires the
  certificate.
- **Loopback endpoints may use either** mutual TLS or a bearer token. Both may
  be configured; at least one credential is required, so an anonymous
  loopback channel is not reachable by configuration.
- Material is read once at `SQLAllocHandle(ENV)`. There is no in-process
  reload, rotation, or renegotiation path: a changed certificate or trust root
  requires a new environment, consistent with ADR 0007 §5's
  no-reconnect rule.

### 3. Bearer token material and precedence

A bearer token is an opaque string presented by the client. Three sources are
defined, in this precedence order **(highest first)**:

1. `transport.token.file` — the value is a path; the token is the file's first
   line with leading and trailing ASCII whitespace removed.
2. `transport.token.env` — the value is the *name* of an environment variable;
   the host reads that variable at `SQLAllocHandle(ENV)`.
3. `transport.token` — the literal value in `driver.properties`.

Only the highest-precedence key with a non-empty value is resolved.
Lower-precedence keys are ignored and not validated, including a lower key
whose value is empty (an empty value counts as not configured, decision 1).
If the selected source cannot yield a token — an unreadable or empty file, or
a named variable that is unset or empty — allocation fails with `IM001`; it
does not fall through. A typo therefore cannot silently select the checked-in
literal.

Precedence rationale: the file is the operator-provisioned, ACL-manageable
secret; the environment variable is the deployment override but the weakest
delivery channel (ADR 0007 decision 4); the literal is the checked-in
development fallback. The file outranks the environment so that a restricted
file is not silently overridden by an ambient variable.

**Loopback restriction.** For a loopback endpoint a bearer token may come only
from `transport.token.file` (a dedicated file with deployment ACLs) or the
deferred private bootstrap. `transport.token.env` and a literal
`transport.token` are inapplicable (`IM001`) whenever a loopback endpoint is
selected, even if a valid higher-precedence file is also configured:
applicability is checked per key before precedence selection, so the source
rule above does not silently ignore them. ADR 0007 decision 4 rejects a local
token delivered through the general environment block, and a literal in a
shared property file is no more private. For a remote endpoint all three
sources are allowed; mutual TLS remains the required credential and the token
is optional (decision 2).

This decision governs how the **host** obtains the token it presents. How the
sidecar obtains and stores its expected copy, including private delivery for a
loopback deployment, is a server-side provisioning concern (decision 9).

- The token is sent as gRPC metadata `authorization: Bearer <token>` on every
  `Call`, including the out-of-band cancel `Call`. It is never placed in a
  `Request` or `Response` field.
- The token is required for a loopback endpoint only when no client
  certificate is configured. For a remote endpoint it is optional and never a
  substitute for mutual TLS.
- The token is read once at environment allocation. There is no refresh. An
  expired or revoked token therefore surfaces mid-session as a `08S01`
  authentication failure (decision 5), not as a reconnect.

### 4. Endpoint scheme rules and local-versus-remote defaults

`transport.endpoint` has the grammar `scheme://host[:port]` with no userinfo,
path, query, or fragment. A trailing `/` is accepted as the empty path; any
other path is rejected. IPv6 literals are bracketed (`[::1]`). The port
defaults to 443.

- `https` is the only accepted scheme, for every host. TLS is mandatory
  (decision 2). There is no plaintext mode: a loopback token travels inside
  TLS, so a local process cannot present a trusted server certificate and
  harvest it.
- A host is loopback when it is an IPv4 literal in `127.0.0.0/8`, the IPv6
  literal `::1`, or the name `localhost` **that resolves exclusively to such
  addresses**. Resolution happens at allocation; if `localhost` resolves to
  any non-loopback address, the endpoint is remote and requires mutual TLS
  (decision 2). The resolved address set validated here is the one the channel
  uses, so a hosts-file or DNS override cannot downgrade the credential rule.
  The unspecified addresses `0.0.0.0` and `::`, multicast, and empty hosts are
  rejected.
- Any other scheme, including `grpc`, `http`, `http+unix`, or a bare
  `host:port`, is a configuration error (`IM001`). TLS is not enabled
  implicitly by a bare host.
- Hostnames are resolved and channels connected at `SQLAllocHandle(ENV)`;
  syntax is validated when the configuration is parsed, so an invalid
  endpoint is `IM001` on the host-only environment before any I/O.

| Aspect | Loopback | Remote |
|---|---|---|
| Scheme | `https` | `https` |
| Server authentication | `transport.tls.ca` or system roots | `transport.tls.ca` or system roots |
| Host authentication | mutual TLS or bearer token | mutual TLS required; token optional |
| Minimum TLS | 1.2 | 1.2 |
| Anonymous | never | never |

There is no "local means trusted" mode. Loopback is a network location, not a
security boundary (ADR 0007 decision 4).

### 5. Authentication failures and SQLSTATE mapping

TLS completes before the first `Request` (with mutual TLS when a client
certificate is configured): the server certificate is validated and, when
configured, the client certificate is presented during the handshake. A
bearer token travels as metadata on every `Call`, including the first; the
server validates it (and the client identity) **before dispatching** that
call. No `hello` or `alloc_env` is processed on an unauthenticated channel.
The handshake plus the first authenticated call are the establish phase for
SQLSTATE purposes; no session exists until both succeed.

- **Establish-time failures report `08001`.** This covers a TLS handshake
  failure, an untrusted, expired, or hostname-mismatched server certificate, a
  rejected client certificate, a required token that the server rejects on the
  first authenticated call, and an unreachable endpoint. The environment is
  allocated host-only without a session and records the failure for the
  connect entrypoints, exactly as an unusable configuration does today;
  `SQLAllocHandle(ENV)` itself still returns the handle.
- **Mid-session failures report `08S01`.** A later `Call` rejected as
  `UNAUTHENTICATED` or `PERMISSION_DENIED`, an expired or revoked token, a
  certificate rejected after establishment, and a closed channel all mark the
  session transport dead. Later calls fail fast with `08S01` and no reconnect
  is attempted (ADR 0007 §3 and §5).
- **Local configuration defects are `IM001`, not auth failures.** A missing
  required key, an unreadable file, malformed PEM, a certificate/key mismatch,
  an auth key under `pipe`, or an invalid endpoint is reported on the
  host-only environment as a configuration error. It is not a `08001`.
- Diagnostics name the key or source that failed and never the secret. An
  authentication error from the peer is summarized by category; the
  authorization header, token, key bytes, and file contents are never copied
  into a diagnostic record.

### 6. Abort grace period

ADR 0007 §3 splits a per-request timeout from session death and allows a
bounded grace before the transport tears the channel down. This ADR fixes the
bound and the sequence:

- On `ipc.timeout.ms` expiry, the gRPC transport cancels the in-flight RPC
  (through its deadline or cancellation token). The runtime task ends; the
  blocking adapter behind `recv` wakes when that completion is observed. The
  timed-out request reports the transport-failure SQLSTATE for its phase —
  `08001` establishing, `08S01` on an established connection (ADR 0002 §2).
- The transport waits up to **5 seconds** (`ABORT_GRACE`) for `recv` to
  return. If it returns within the grace, the session stays alive and later
  requests proceed.
- If `recv` has not returned after the grace, the transport closes the
  channel and shuts down the runtime task, which unblocks `recv`
  unconditionally, and marks the environment dead. Subsequent calls fail fast
  with `08S01`; there is no reconnect.
- **User-issued cancel backstop.** A user's `SQLCancel`/`SQLCancelHandle`
  (ADR 0002 §4) whose target is still in flight is a second unary `Call` with
  the same `ipc.timeout.ms` deadline. If it cannot be delivered or
  acknowledged within that deadline plus `ABORT_GRACE`, the host follows
  ADR 0002 §4's cancel-ack-timeout row: the original in-flight call and the
  cancel call report `08001`, and the session is torn down. This does not
  change the SQLSTATE of a request that timed out on its own: the transport's
  internal post-timeout cancellation has no ODBC call of its own, and the
  timed-out request keeps the phase-based `08001` or `08S01` from the first
  bullet.
- `ABORT_GRACE` is a fixed 5-second transport constant in v1, not a property
  key. It is independent of `ipc.timeout.ms`; when `ipc.timeout.ms=0` disables
  the deadline, the grace never starts. A deployment-tunable key can be added
  later if operation shows a need.

### 7. Secret handling and redaction

- The token and any private-key material are held behind a secret type whose
  `Debug`, `Display`, and serialization are redacted. `DriverConfig` must not
  expose them through a derived `Debug` or an error message.
- The token buffer is best-effort zeroized on drop.
- Paths may appear in configuration errors (they are not secrets); file
  contents, PEM bytes, the `Authorization` header value, and the token never
  do.
- No secret is written to stdout, and the sidecar keeps its logs on stderr
  (ADR 0007 decision 4).
- The gRPC client's tracing and logging redact or omit the `Authorization`
  metadata and key bytes. No trace level, including a verbose transport trace,
  may emit raw request metadata, PEM contents, or the token.
- A malformed value is reported as malformed, never echoed.

### 8. No second transport and no anonymous fallback

These keys tune the one gRPC transport. They do not select a transport
(`transport.type` does), do not enable a socket or plaintext mode, and do not
provide a way to turn authentication off. A `grpc` configuration without the
required material fails allocation; it never degrades to an unauthenticated
connection.

### 9. Deferred

Recorded here and in `docs/deferred.md`-style terms; none is required to
implement the host client:

- Certificate provisioning, issuance, and rotation UI or automation.
- Encrypted private keys and passphrase sourcing; Windows certificate-store
  selection (PEM files only in v1).
- Token provisioning mechanics: how a per-spawn token reaches a local sidecar
  privately (an inherited handle or a restricted-ACL bootstrap) and token
  refresh or rotation.
- Authorization policy: which authenticated principal may submit SQL or use
  the sidecar's stored DSN, UID, and PWD.
- Audit-log shipping.
- Server-side listener and credential configuration keys; the Rust/C#/Java
  server SDK tasks own those.

## Alternatives considered

- **One opaque `transport.auth` blob.** Rejected: it cannot be validated at
  allocation, hides which material is missing, and makes redaction and
  precedence ambiguous.
- **A skip-verify or insecure key.** Rejected by ADR 0007 decision 4; such a
  key turns a deployment error into a silent downgrade.
- **Bearer token instead of mutual TLS for remote.** Rejected: ADR 0007
  requires mutual TLS so the sidecar authenticates the host; a token is a
  weaker shared secret and does not satisfy that decision.
- **Token in a protobuf envelope field.** Rejected: it changes the wire schema
  and `PROTOCOL_VERSION`, puts a secret in the message stream where redaction
  and logging are harder, and gRPC metadata is the transport-native place for
  it.
- **Plaintext loopback with a token.** Rejected: a local process can bind the
  endpoint and harvest the token; loopback still uses TLS, and loopback is not
  a trust boundary.
- **Environment-variable token only, or ranked above the file.** Rejected: an
  environment value is readable by same-user processes, so the file (with
  deployment ACLs) outranks it, and a loopback token must come from the file
  source. A private bootstrap is deferred.
- **A literal loopback token in `driver.properties`.** Rejected: a shared
  property file is the same general-readability problem ADR 0007 decision 4
  rejects for the environment block; loopback uses the dedicated file source.
- **Auth keys in the registry.** Rejected for v1: the existing transport keys
  are property-file only and mixing secret material into `ODBCINST.INI` adds a
  second discovery path without a requirement. A future decision can add
  registry-sourced trust roots.
- **An `ipc.abort.grace.ms` key.** Rejected for v1: one fixed bound keeps the
  surface small; the value is not deployment-sensitive.

## Consequences and risks

- The keys are additive and grpc-only, so every existing pipe configuration
  and deployment is unaffected.
- A remote deployment must provision a trust root and a client certificate.
  A loopback deployment must provision a server certificate or trust root,
  plus either a client certificate or a token; a loopback token must live in
  an ACL-restricted file, because the environment and literal sources are
  rejected there.
- File-based material relies on deployment ACLs; the host can check
  readability but cannot enforce who else may read the file.
- No in-process rotation or reconnect means a revoked credential is recovered
  by opening a new environment, not by a retry.
- The client-auth task implements the parsing and validation in
  `sdk/src/config.rs`, the TLS/token client in the gRPC transport, and the
  replacement of the host-only `IM001` branch in
  `sdk/src/odbc/ffi/env.rs`. The server SDK tasks implement the matching
  validation; a server that accepts a call without the required credential
  violates this ADR.
- `PROTOCOL_VERSION = 1` and the pipe wire format are unchanged.

## Implementation status

- **Host client, landed (`7-grpc-client-auth`).** The keys in decision 1,
  endpoint classification, the TLS/mTLS/token client, auth before dispatch,
  and the `08001`/`08S01` mapping are implemented behind the `flex-odbc`
  `grpc` feature. A `grpc` configuration without the required material fails
  allocation; it never degrades to an unauthenticated connection.
- **Server side (Rust), landed (`7-grpc-server-sdk-rust`).**
  `crates/flex-odbc-server` requires TLS, rejects an anonymous configuration,
  validates a configured bearer token on every call (including cancel) before
  dispatch, requires a client certificate when a client CA is configured, and
  never logs the token or key material. The Rust sample `--grpc` mode uses it.
- **End-to-end conformance, landed (`7-grpc-conformance`).** The harness
  proves the client contract end to end: a wrong token is an establish failure
  (`08001`), a missing loopback credential is `IM001`, mutual TLS without a
  client certificate is `08001`, and the in-process CSV session runs the
  lifecycle and golden tiers. The ADR 0008 §6 five-second `ABORT_GRACE`
  channel-teardown backstop is not implemented in v1 (see
  `docs/deferred.md`).
- **Server side (C# and Java), landed (`7-grpc-server-sdks-csharp-java`).**
  Each sample implements the same server contract over a TLS-only listener:
  bearer-token and/or mutual-TLS authentication before dispatch, one session
  per channel, cancel interception, the 64 MiB bound, a bounded idle close,
  exactly-once cleanup, and stderr-only logging. The flag surface matches the
  Rust sample (`--grpc --tls-cert --tls-key [--client-ca] [--token-file]
  [--idle-timeout-ms]`).
- **Deployment guide, documented (`7-grpc-deployment-docs`).**
  [docs/grpc-deployment.md](../grpc-deployment.md) records the operator
  surface: the feature build, key reference, loopback and remote examples,
  endpoint/trust-root rules, provisioning, failure SQLSTATEs, and the
  timeout/idle policy. ADR 0007 remains the parent decision for selector,
  framing, session fate, and the security model.
- **Queued:** deployment automation (endpoint provisioning, certificate and
  token distribution, rotation), authorization policy, and audit shipping.
  The ADR 0008 §6 `ABORT_GRACE` channel-teardown backstop remains deferred in
  v1.
