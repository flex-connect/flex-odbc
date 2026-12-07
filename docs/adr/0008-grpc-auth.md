# ADR 0008: gRPC authentication material and configuration shape

- **Status:** Accepted (design). The gRPC transport, authentication material,
  and server SDKs are queued and not implemented.
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `7-grpc-auth-adr`)
- **Related:** ADR 0007 (gRPC transport: selector, framing, session fate,
  trust boundary), ADR 0002 §2 (deadline and `08001`/`08S01` transport
  failure), §7 (remote transport needs its own security model), ADR 0001
  (sidecar per environment)
- **Amends:** ADR 0007 decision 4 by fixing the client-side authentication
  material, its property keys, and the endpoint rules. It changes no decided
  behavior; it supplies the contract the client-auth task must implement.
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
| `transport.tls.ca` | conditional | PEM file of trust roots |
| `transport.tls.cert` | conditional | PEM file, client certificate chain |
| `transport.tls.key` | conditional | PEM file, client private key |
| `transport.tls.server_name` | no | DNS name or IP literal string |
| `transport.token` | no | literal token string |
| `transport.token.file` | no | file path; whole first line is the token |
| `transport.token.env` | no | environment variable name |

- An empty value counts as absent, matching the existing loader rule for
  every other key.
- A file path is absolute, or relative to the same configuration directory the
  loader uses for `implementation.cmd` and `setup.schema` (the property file
  that was consulted, or the DLL directory for a registry-only configuration).
  The process CWD is never the base. No environment-variable or `~` expansion
  is performed.
- Certificates, keys, and trust roots are **PEM only** in v1. DER, PKCS#12,
  and the Windows certificate store are not read.
- There is no `transport.tls.insecure`, no skip-verify flag, no cipher or ALPN
  override, and no configurable minimum TLS version. ADR 0007 already rejects
  unauthenticated TLS; a key that disables verification is not part of the
  surface and must not be added by the client-auth task.

### 2. Server authentication and mutual TLS

- `transport.endpoint` with an `https` scheme always uses TLS 1.2 or later,
  with TLS 1.3 preferred. There is no plaintext remote mode.
- When `transport.tls.ca` is set, the server certificate chain is validated
  against exactly those roots; the system store is not also consulted. When it
  is absent, the Windows system trust store is used. The key selects the root
  set; it does not add to it.
- The server certificate must be valid for the endpoint host, or for
  `transport.tls.server_name` when that override is set. The override changes
  the name used for SNI and verification; it does not weaken verification.
  It exists for an endpoint reached by IP, a load balancer alias, or a local
  listener whose certificate names a host the client does not otherwise use.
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

A bearer token is an opaque string presented by the client. Three mutually
exclusive sources select it, in this precedence order **(highest first)**:

1. `transport.token.env` — the value is the *name* of an environment variable.
   The host reads that variable at `SQLAllocHandle(ENV)`.
2. `transport.token.file` — the value is a path; the token is the file's first
   line with leading and trailing ASCII whitespace removed. A file with no
   non-empty first line is a configuration error, not an empty token.
3. `transport.token` — the literal value in `driver.properties`.

The highest-precedence source that yields a non-empty value is used; lower
sources are ignored. An unset or empty `transport.token.env` variable, an
unreadable token file, or an empty literal counts as **absent** and falls
through to the next source, except that a configured source that cannot be
read at all (a missing file, an unset named variable when it is the only
source, a malformed value) ends resolution with `IM001` when a token is
required and no later source supplies one.

Precedence rationale: the environment variable is the deployment-local
override, the file is the operator-provisioned secret, and the literal is the
checked-in development fallback. Making the literal lowest lets a deployment
override a shipped value without editing the property file. The general
environment block is the weakest delivery channel (ADR 0007 decision 4), so a
deployment that cares about same-user process isolation uses the file (or,
later, a private bootstrap) rather than the environment variable.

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
defaults to 443 for `https` and 80 for `http`.

- `https` is valid for every host. TLS is mandatory (decision 2).
- `http` is valid **only** for a loopback host and **only** when a bearer
  token is configured. Plaintext is never accepted for a non-loopback host,
  and a plaintext loopback endpoint without a token is rejected.
- A host is loopback when it is the literal `localhost` (case-insensitive), an
  IPv4 literal in `127.0.0.0/8`, or the IPv6 literal `::1`. The unspecified
  addresses `0.0.0.0` and `::`, multicast, and empty hosts are rejected.
- Any other scheme, including `grpc`, `http+unix`, or a bare `host:port`, is a
  configuration error (`IM001`). TLS is not enabled implicitly by a bare
  host.
- Hostnames are resolved and channels connected at `SQLAllocHandle(ENV)`;
  syntax is validated when the configuration is parsed, so an invalid
  endpoint is `IM001` on the host-only environment before any I/O.

| Aspect | Loopback | Remote |
|---|---|---|
| Scheme | `https`, or `http` with a token | `https` only |
| Server authentication | `transport.tls.ca` or system roots | `transport.tls.ca` or system roots |
| Host authentication | mutual TLS or bearer token | mutual TLS required; token optional |
| Minimum TLS | 1.2 | 1.2 |
| Anonymous | never | never |

There is no "local means trusted" mode. Loopback is a network location, not a
security boundary (ADR 0007 decision 4).

### 5. Authentication failures and SQLSTATE mapping

Authentication is completed before the first `Request`: the TLS handshake
validates the server, the client certificate is presented, and the token
metadata accompanies every call. No `hello` or `alloc_env` request is sent on
an unauthenticated channel.

- **Establish-time failures report `08001`.** This covers a TLS handshake
  failure, an untrusted, expired, or hostname-mismatched server certificate, a
  rejected client certificate, a required token that the server rejects at
  channel establishment, and an unreachable endpoint. The environment is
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
bound:

- On `ipc.timeout.ms` expiry, the gRPC transport cancels the in-flight RPC
  (and any cancel RPC) and unblocks `recv`. The request reports the
  transport-failure SQLSTATE (`08001` establishing, `08S01` on an established
  connection) as ADR 0002 §2 requires.
- The transport then waits up to **5 seconds** (`ABORT_GRACE`) for the
  cancellation to complete. If `recv` unblocks within the grace, the session
  stays alive and later requests proceed.
- If `recv` is still blocked after the grace, the channel is closed and the
  environment is marked dead. Subsequent calls fail fast with `08S01`; there
  is no reconnect.
- `ABORT_GRACE` is a fixed 5-second transport constant in v1, not a property
  key. It is independent of `ipc.timeout.ms`; when `ipc.timeout.ms=0` disables
  the deadline, the grace never starts. A deployment-tunable key can be added
  later if operation shows a need.
- The same grace applies to a cancel that cannot be delivered or acknowledged:
  once the cancel backstop expires, the session is torn down rather than left
  with a permanently stuck `recv`.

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
- **Plaintext remote or plaintext loopback without a token.** Rejected:
  loopback is not a trust boundary.
- **Environment-variable token only.** Rejected: an environment value is
  readable by same-user processes; the file source (with deployment ACLs) is
  stronger, and a private bootstrap is deferred.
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
  A loopback deployment must provision either a client certificate or a
  token; the simplest local setup is a token.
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

- **Not implemented.** `transport.type`, `transport.endpoint`, and
  `protocol.type` parse and validate, and a `grpc` configuration allocates a
  host-only environment reporting `IM001` (ADR 0007, `7-transport-config`
  #176). None of the authentication keys in decision 1 exists yet.
- **Queued:** `7-grpc-client-auth` implements this contract in the host
  (configuration, endpoint validation, TLS/mTLS/token client, auth-before-
  handshake, SQLSTATE mapping, and channel close on `free_env`). The
  `7-grpc-server-sdk-*` tasks implement the server side. ADR 0007 remains the
  parent decision for selector, framing, session fate, and the security model.
