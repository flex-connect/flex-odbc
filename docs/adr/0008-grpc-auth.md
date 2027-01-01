# ADR 0008: gRPC authentication material and configuration shape

- **Status:** Accepted (design). The host client is landed and the Rust, C#,
  and Java gRPC server SDKs implement the server side; deployment automation
  is not implemented and is operator-owned tooling (decision 10). Amended
  2026-12-08 by `5-config-registry-only`: the material is configured as
  `ODBCINST.INI` driver-key values (ADR 0007 decision 1a), and only the
  token-file source remains. Amended 2026-12-09 by
  `7-grpc-credential-lifecycle-adr`: decision 10 settles the credential
  lifecycle and the host/tooling boundary; deployment automation remains
  operator-owned tooling. Amended 2026-12-09 by `7-grpc-system-trust-adr`:
  decision 1 removes `TransportTlsCa`, decision 2 narrows server trust to the
  Windows system store only, and decision 11 settles the test-only trust seam.
  The `7-grpc-system-trust` implementation landed 2026-12-10: the host, the
  fixtures, the scripts, and the conformance tiers use the Windows system
  store and the feature-gated test trust seam. Amended 2026-12-16 by
  `7-launch-owned-material`: launch-mode SPKI pinning is a production trust
  source scoped to one host-launched child (decision 12), and a remote
  endpoint no longer requires mutual TLS — at least one client credential, a
  certificate pair or a bearer token, is required (decision 2).
  The deployment and operator guide is
  [docs/developer/grpc-deployment.md](../developer/grpc-deployment.md).
- **Implementation:** partial — `sdk/src/ipc/grpc.rs`, `crates/flex-odbc-server/src/authorization.rs`; deployment automation is operator-owned tooling
- **Date:** 2026-12-07
- **Deciders:** project owner (delegated to the task architect for queue task
  `7-grpc-auth-adr`)
- **Related:** ADR 0007 (gRPC transport: selector, framing, session fate,
  trust boundary), ADR 0002 §2 (deadline and `08001`/`08S01` transport
  failure), §7 (remote transport needs its own security model), ADR 0001
  (sidecar per environment)
- **Amends:** ADR 0007 decision 4 by fixing the client-side authentication
  material, its property keys, and the endpoint rules. Decision 1 also
  supersedes the `TransportTlsCa` row of ADR 0007 decision 1a's mapping. It
  supplies the contract that implements decision 4; it changes no pipe
  behavior.
- **Wire impact:** none to `proto/*.proto` or `PROTOCOL_VERSION = 1`. A token
  travels as gRPC metadata, not as a `Request` field; TLS and HTTP/2 framing
  are below the envelope.

## Context

ADR 0007 decision 4 fixes the security model for a remote transport: the host
is always the client, there is no anonymous mode, loopback is not a trust
boundary, remote endpoints require TLS 1.2+, and a failure to
authenticate is a transport failure. (This ADR's 2026-12-16 amendment narrows
"mutual TLS" to "at least one client credential", a certificate pair or a
bearer token; decision 2.) It deliberately does not name the
configuration keys or the exact shapes of the material, because none of that
existed when the transport was designed.

The gap is concrete. `sdk/src/config.rs` validates `transport.type`,
`transport.endpoint`, and `protocol.type`, but knows nothing about certificates
or tokens. `sdk/src/odbc/ffi/env.rs` allocates a host-only environment for a
`grpc` configuration and reports `IM001`; there is no client to authenticate.
The `7-grpc-client-auth` task implements the client from the keys this ADR
fixes.

Scope of this ADR is the **host-side client material and its configuration
shape**: server trust (the Windows system store), client certificate and key,
server-name override, bearer token sources, endpoint scheme rules,
local-versus-remote defaults, the authentication-to-SQLSTATE mapping, and how
a per-request abort unblocks the host receive. Server-side
listener configuration and remote audit shipping stay deferred (decision 9);
the authorization decision point is settled in ADR 0007 §4a. Credential
provisioning and rotation are settled by decision 10.

## Decisions

### 1. Property keys and applicability

All authentication values live under the resolved `ODBCINST.INI` driver key
(ADR 0007 decision 1a), alongside the transport values. They are strings
(`REG_SZ`, or `REG_EXPAND_SZ` with `%VAR%` references expanded) and apply to
the gRPC transport, which is the only transport; a stale
`TransportType` value is not configuration (ADR 0007 decision 6).

| Registry value | Former property key | Required | Shape |
|---|---|---|---|
| `TransportTlsCert` | `transport.tls.cert` | conditional | PEM file, client certificate chain |
| `TransportTlsKey` | `transport.tls.key` | conditional | PEM file, client private key |
| `TransportTlsServerName` | `transport.tls.server_name` | no | DNS name (verification target; no SNI for an IP literal) |
| `TransportTokenFile` | `transport.token.file` | no | file path; first line, ASCII-trimmed, is the token |

- `TransportTlsCa` is removed from the accepted host configuration. Server
  authentication trusts the Windows system store only (decision 2); there is no
  external PEM root bundle and no replace semantics. A stale
  `TransportTlsCa` value is an unknown value and is ignored, consistent with
  the registry-only rule; it selects no roots and is not a configuration
  error. The outcome is fail-closed: if the sidecar certificate does not chain
  to the system store, establish fails with `08001`, never with a weaker
  connection.
- As with the other driver-key values, an empty value counts as absent.
- A file path is absolute, or relative to the DLL directory (ADR 0007
  decision 1a). The process CWD is never the base. No environment-variable or
  `~` expansion is performed. (`SetupSchema` is deliberately not the model
  here; the setup engine requires it to be absolute.)
- Client certificates and keys are **PEM only** when configured as files in
  v1. DER and PKCS#12 files are not read, and the Windows certificate store is
  not used to select a client certificate or key (decision 10). Server trust
  roots are not a driver-key value at all: they come from the Windows system
  store (decision 2).
- Every endpoint is `https`, so TLS material applies to loopback and remote
  alike; there is no plaintext mode in which TLS keys would be inapplicable.
- There is no `transport.tls.insecure`, no skip-verify flag, no cipher or ALPN
  override, and no configurable minimum TLS version. ADR 0007 already rejects
  unauthenticated TLS; a key that disables verification is not part of the
  surface and must not be added by the client-auth task.

### 2. Server authentication and mutual TLS

- `TransportEndpoint` always uses `https` with TLS 1.2 or later, with TLS 1.3
  preferred. There is no plaintext mode, for loopback or remote.
- When the channel opens, the server certificate chain is validated against
  the **Windows system trust store, and only that store**. There is no
  per-deployment PEM root bundle, no key that replaces or adds to the store,
  and no custom-root path in the host. An enterprise or private CA is
  distributed to the machine's system store by OS policy (for example AD
  CS/GPO), or the sidecar presents a certificate issued by a CA the store
  already trusts; either way the driver reads the store, not a file. An empty
  or unreadable store is a local configuration error (`IM001`); a certificate
  that does not chain is `08001` at establish. Neither case falls back to a
  weaker trust decision.
- The server certificate must be valid for the endpoint host, or for
  `TransportTlsServerName` when that override is set. The override changes
  the name used for SNI and verification; it does not weaken verification.
  It exists for an endpoint reached by IP, a load balancer alias, or a local
  listener whose certificate names a host the client does not otherwise use.
  A DNS name is sent as SNI; an IP-literal override is only the verification
  target (RFC 6066 does not carry an IP in SNI).
- Mutual TLS is configured by `TransportTlsCert` plus `TransportTlsKey`,
  which must be set together. One without the other is a configuration error
  (`IM001`). The certificate file is the client chain, leaf first; the key is
  an unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1). The pair is
  validated locally at allocation: the leaf certificate's public key must match
  the private key, and a mismatch is `IM001`. Encrypted keys and passphrases are
  not accepted in v1 (decision 10).
- **Every endpoint requires at least one client credential.** A client
  certificate pair, a bearer token, or both; neither is `IM001`. Remote and
  loopback use the same rule, and a token is no longer a loopback-only
  substitute for mutual TLS. The sidecar's policy remains the authority: a
  server that requires mutual TLS or a token rejects an unauthenticated host,
  which surfaces as `08001` at establish or `08S01` on a later call. An
  IP-allowlist-only anonymous host is not part of this decision.
- **Launch mode is the exception on the server-trust side.** A host-launched
  child is authenticated by a per-child SPKI pin the host minted, in place of
  the system store (decision 12). Every other endpoint still trusts the
  Windows system store, and only that store.
- Material is read once at `SQLAllocHandle(ENV)`. There is no in-process
  reload, rotation, or renegotiation path: a changed client certificate, or a
  system store changed after allocation, requires a new environment,
  consistent with ADR 0007 §5's no-reconnect rule.

### 3. Bearer token material: the file source only

A bearer token is an opaque string presented by the client. Its only
configuration source is `TransportTokenFile` (formerly `transport.token.file`):
the value is a path, and the token is the file's first line with leading and
trailing ASCII whitespace removed.

If the value is non-empty but the file is unreadable, empty, or yields no
token, allocation fails with `IM001`; it does not fall through to another
source. A missing or empty value means no token is configured, which is valid
only when a client certificate pair is configured (decision 2).

The former `transport.token` (a literal token string) and `transport.token.env`
(the name of an environment variable) sources are removed. A literal secret
does not belong in `ODBCINST.INI`, which is machine-readable and usually
world-readable, and the environment is the weakest delivery channel (ADR 0007
decision 4). The file source is the one an operator can ACL, and it is the
only source that satisfies the loopback rule below, so keeping a single source
removes the precedence question and the ambiguity between a file and an
ambient override. A driver key that still carries a value named
`TransportToken` or `TransportTokenEnv` is treated as an unknown value and
ignored.

**Loopback restriction.** For an operator-started loopback endpoint a bearer
token may come only from `TransportTokenFile`, a dedicated file with deployment
ACLs (decision 10). In launch mode the host mints the token and delivers it to
the child over the inherited stdin pipe; `TransportTokenFile` is not read in
launch mode (ADR 0021 decision 9, decision 12).

This decision governs how the **host** obtains the token it presents. How the
sidecar obtains its expected copy, and how both copies are delivered and
rotated for a local deployment, is settled by decision 10.

- The token is sent as gRPC metadata `authorization: Bearer <token>` on every
  `Call`, including the out-of-band cancel `Call`. It is never placed in a
  `Request` or `Response` field.
- The token is required only when no client certificate is configured, for a
  loopback or a remote endpoint alike (decision 2).
- The token is read once at environment allocation. There is no refresh. An
  expired or revoked token therefore surfaces mid-session as a `08S01`
  authentication failure (decision 5), not as a reconnect.

### 4. Endpoint scheme rules and local-versus-remote defaults

`TransportEndpoint` has the grammar `scheme://host[:port]` with no userinfo,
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
  any non-loopback address, the endpoint is remote (decision 2). The
  credential rule is the same either way. The resolved address set validated here is the one the channel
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
| Server authentication | Windows system trust store (launch mode: per-child SPKI pin) | Windows system trust store |
| Host authentication | client certificate pair, bearer token, or both; at least one | same; at least one |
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
  launch-mode SPKI pin mismatch (decision 12), a rejected client certificate, a required token that the server rejects on the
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
  a launch-mode material minting or delivery failure, an auth key under `pipe`,
  or an invalid endpoint is reported on the
  host-only environment as a configuration error. It is not a `08001`.
- Diagnostics name the key or source that failed and never the secret. An
  authentication error from the peer is summarized by category; the
  authorization header, token, key bytes, and file contents are never copied
  into a diagnostic record.

### 6. Abort unblocks the receive synchronously

ADR 0007 §3 splits a per-request timeout from session death. In the v1 gRPC
transport the host-side receive cannot outlive the abort, so there is no grace
window and no channel-teardown backstop:

- On a missed request deadline, the session calls `SessionAbort::abort`.
  `GrpcAbort::abort` cancels every registered in-flight RPC token and,
  independently, enqueues `IpcError::Aborted` on the transport's blocking result
  channel before it returns. `recv` blocks on that channel, not on the RPC, so
  it returns unconditionally; no runtime completion has to be observed.
- The reader loop treats `IpcError::Aborted` as a per-request event: it discards
  it and keeps receiving, so the session stays alive and later requests proceed
  (ADR 0007 §3). The timed-out request reports the transport-failure SQLSTATE
  for its phase — `08001` establishing, `08S01` on an established connection
  (ADR 0002 §2).
- A truly closed channel, a malformed reply, or a failed authentication stays
  fatal: `recv` reports it, the reader loop stops, and the environment is
  marked dead. Subsequent calls fail fast with `08S01`; there is no reconnect.
- **User-issued cancel.** A user's `SQLCancel`/`SQLCancelHandle` (ADR 0002 §4)
  whose target is still in flight is a second unary `Call` under the deadline
  of the operation it targets. A missed acknowledgement follows ADR 0002 §4's
  cancel-ack-timeout row: the cancel call reports `08001`, the transport
  abandons the in-flight calls, and the session stays usable. This does not
  change the SQLSTATE of a request that timed out on its own: the transport's
  internal post-timeout cancellation has no ODBC call of its own, and the
  timed-out request keeps the phase-based `08001` or `08S01` from the first
  bullet.
- There is no `ABORT_GRACE` constant and no watchdog. The seam contract —
  `SessionAbort` MUST unblock an in-progress `recv` — is met synchronously by
  the sentinel enqueue, so a grace timer could fire only for a transport that
  violates that contract. A deployment-tunable key is therefore not warranted.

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

- Authorization policy: which authenticated principal may submit SQL or use
  the sidecar's stored DSN, UID, and PWD. Settled in ADR 0007 §4a as a
  server-SDK decision point over the listener principal and request context;
  the host still never authorizes.
- Audit-log shipping. The decision audit is local stderr (ADR 0007 §4a);
  shipping it to a remote collector remains operator-owned.
- Per-certificate client identity (the TLS subject) beyond the listener
  principal is not adopted in v1 (ADR 0007 §4a).
- Server-side listener and credential configuration keys; the Rust/C#/Java
  server SDK tasks own those.
- Encrypted private keys, passphrase sources, and a Windows certificate-store
  mode. Decision 10 fixes v1 as unencrypted PEM files; adding any of them
  later needs a new decision, not a driver patch.
- Credential issuance and rotation **automation**. Decision 10 fixes the
  contract and the host/tooling boundary; the tooling itself is operator-owned
  and outside this repository.

### 10. Credential lifecycle and the host/tooling boundary

The host reads every credential once at `SQLAllocHandle(ENV)` and never
reloads, refreshes, renegotiates, or reconnects (decisions 2 and 3). This
decision settles how that read-once material is produced, delivered, rotated,
and recovered, and which steps belong to the host, the sidecar, and deployment
tooling. It adds no configuration key, no wire field, and no SQLSTATE.

#### 10.1 Bearer-token delivery to a local sidecar

The host reads `TransportTokenFile`; the sidecar reads `--token-file`. Both
read a file, once, at their own start. The v1 delivery mechanism is therefore a
**restricted-ACL file**: deployment tooling mints a fresh token per sidecar
start, writes it to a file that is not group- or world-readable, and grants
read access only to the account that runs the host and the account that runs
the sidecar. The same token goes into the host's file and the sidecar's file
(or both name one file whose ACL covers both accounts), and the driver key's
`TransportTokenFile` and the sidecar's `--token-file` name it. The ACL is the
privacy boundary; the directory is not.

An inherited-handle private bootstrap is **not adopted for an operator-started
or remote sidecar**. In those deployments the host neither spawns nor
supervises the sidecar (ADR 0007), so no parent process can hand a handle to
the child. The one host-spawned path is launch mode (ADR 0021), and there the
host delivers its own minted material over the child's inherited stdin pipe
(decision 12); that is a host-owned credential channel, not a general
handle-passing API.

The driver key is machine-scoped, so its `TransportTokenFile` must be readable
by every account that loads the driver. When the token must be per-user, run
the host and the sidecar under one service account, or scope the file's ACL to
exactly the accounts that share the key. The host checks only that it can read
the file; it cannot enforce who else can.

#### 10.2 Refresh and rotation

There is no token refresh and no in-process rotation. The host presents the
token it read at allocation for the life of the environment. A deployment
rotates by minting a new token and re-establishing:

1. Mint the new token and write it to a new ACL-restricted file; do not
   overwrite the live file in place.
2. Restart the sidecar with `--token-file` pointing at the new token.
3. Point the driver key's `TransportTokenFile` at the new file and allocate a
   new environment.

Environments allocated before the rotation hold the old token. Once the
sidecar no longer accepts it, their next `Call` is rejected as
`UNAUTHENTICATED` and reports `08S01` (decision 5); they are not retried or
reconnected and must be replaced. An environment allocated after the sidecar
rotated but still reading a stale token fails its first authenticated call
with `08001`. Deployment tooling owns the ordering and the drain of old
environments. A short-lived token is rotated the same way; the host does not
parse, refresh, or extend it. This token is the host-to-sidecar credential and
is separate from data-source OAuth2 refresh (ADR 0009), which never crosses
this boundary.

#### 10.3 Certificates: issuance, renewal, and the store

The host and the sidecar read PEM files once. Certificate issuance, CA
custody, distribution, renewal, and the restart ordering that publishes a new
server or client certificate are **deployment tooling**, not driver behavior:

- Issue and renew out of band; keep the CA key offline; distribute the leaf
  chain and key as ACL-restricted PEM files.
- Rotate a client certificate by replacing the host's `TransportTlsCert` and
  `TransportTlsKey` files and allocating a new environment. Rotate a server
  certificate by replacing the sidecar's `--tls-cert` and `--tls-key` files and
  restarting it. A host whose system store does not trust the new
  certificate, or that sees a certificate that does not validate, reports
  `08001` at establish; a live environment never picks up a new file.
- The Windows certificate store is not a client-identity source in v1. There
  is no store or thumbprint key and the host does not enumerate the store to
  select a client certificate or key; the system trust store is the only root
  set for server authentication (decision 2). Tooling may export a
  certificate and key from the store to PEM and ACL the files; a store-backed
  mode would need its own selection and private-key-access design.

#### 10.4 Encrypted private keys and passphrases

v1 accepts only an unencrypted PEM private key (PKCS#8, PKCS#1, or SEC1), as
decision 2 requires. An encrypted key has no accepted passphrase source: a
passphrase in the driver key or an environment variable would be the weakest
delivery channel, and a driver cannot prompt. Operators protect the key at
rest with a file ACL and, optionally, transparent OS-level encryption such as
EFS or BitLocker, and export an unencrypted PEM for the driver to read. An
encrypted or malformed key fails local validation as `IM001`. Supporting
encrypted keys later requires a passphrase-source decision; it is not a driver
patch.

#### 10.5 Who owns what

| Step | Host (`flex_odbc.dll`) | Sidecar / server SDK | Deployment tooling |
|---|---|---|---|
| Mint bearer token | launch mode only, per child spawn | no | yes, per sidecar start |
| Deliver and ACL the token file | reads once (operator-started); not read in launch mode | reads once (`--token-file`) | writes, ACLs, names the path |
| Issue, renew, and distribute certificates | no | reads once | yes |
| Export from the Windows store | no | no | yes (to PEM) |
| Validate material locally | yes (parse, cert/key match) | yes | no |
| TLS handshake and auth before dispatch | client side | server side | no |
| Map failures to SQLSTATEs | `IM001`/`08001`/`08S01` | rejects; never logs secrets | no |
| Reload, refresh, reconnect | never | new listener config on restart | orchestrates restart and reallocation |
| Authorization policy | out of scope (never authorizes) | sidecar-owned (ADR 0007 §4a) | out of scope |
| Remote audit-log shipping | out of scope | sidecar-owned | out of scope |

The host never fetches, enrolls, renews, or stores a credential beyond the
lifetime of the environment. Deployment tooling does not run inside the host
process and is not shipped by this repository.

#### 10.6 Lifecycle failures and SQLSTATEs

Decision 5's mapping is unchanged; these lifecycle events reuse it:

| Event | SQLSTATE |
|---|---|
| Rotated token file unreadable, empty, or ACL-denied at allocation | `IM001` |
| Encrypted, malformed, mismatched, missing, or unreadable key material at allocation | `IM001` |
| Token rotated or revoked while an environment is live | `08S01` on the next call |
| New environment allocated with a stale token after the sidecar rotated | `08001` on the first authenticated call |
| Server or client certificate expired, or rejected by the peer at establish | `08001` |
| Server still serving an old certificate, or a system store that does not trust it | `08001` |
| Store-only deployment with no PEM material | `IM001` |

No lifecycle event adds a SQLSTATE, a retry, or a reconnect. Recovery is a new
environment after the material is corrected.

### 11. Test-only trust seam

The conformance tiers need a hermetic TLS server whose certificate is not
issued by a publicly trusted CA. The production surface is system-store-only
(decision 2), so the tests must not install a root into the machine or user
store and must not carry a production configuration key that selects one.
Instead the host crate exposes a **test-only trust seam** compiled out of the
release build:

- A Cargo feature `test-trust-roots` on `flex-odbc`, off by default. The
  release DLL and every shipped artifact are built without it.
- The seam is compiled for the host crate's own unit tests under `cfg(test)`
  and for the external tiers under the feature. Under it, a process-global
  trust-root injection is consulted when the gRPC client plan is built. The
  injected PEM replaces only the root set; hostname verification, the TLS 1.2
  floor, the client identity, and the token path are unchanged. A guard
  installs the roots before `SQLAllocHandle(ENV)` and clears them when
  dropped; the test tiers remain serialized (`--test-threads=1`).
- `flex-odbc-test-support` enables the feature and wraps the guard, so the
  fixture hands the server certificate PEM to the seam instead of writing
  `TransportTlsCa` into the driver key.
- The same feature adds two non-ODBC C exports to a **test DLL** build
  (`FlexOdbcTestSetTrustRoots` / `FlexOdbcTestClearTrustRoots`) so the ABI and
  separate-DLL conformance tiers can inject roots into a loaded DLL. They use
  the same `extern "system"` and guard boundary rules as the ODBC exports and
  validate the pointer and length before copying. They are absent from the
  release DLL and from `sdk/abi-tests/exported-symbols.txt`, and they do not
  change the ODBC export table the gate checks.
- The gate builds the feature-enabled DLL as a distinct artifact and passes it
  explicitly to the ABI tests and the `--dll` tier; the release
  `flex_odbc.dll` is never used for a TLS conformance run. If a DLL without
  the seam is loaded, the TLS cases fail with an explicit "test trust seam
  absent" error rather than silently falling back to the system store.
- Release builds are package-scoped (`cargo build --release -p flex-odbc`,
  never `--workspace --release` for the shipped DLL), so feature unification
  from a test-only dependency cannot compile the seam into the release
  artifact. The gate also asserts that the release DLL exports no
  `FlexOdbcTest*` symbol, in addition to the ODBC export-table check.
- The seam is unreachable from a driver key, DSN, connection string, or
  environment variable. It exists only in a test artifact compiled with the
  feature (or the crate's own `cfg(test)` build).

This decision adds no wire field, SQLSTATE, or production configuration.
Rejected alternatives are in the next section.

### 12. Launch-mode pinning is a production trust source

A host-launched sidecar (ADR 0021) is authenticated by a per-child SPKI pin,
not by the Windows system store. This is a production trust source, and it is
the only one besides the store:

- At each spawn the host mints an ephemeral self-signed server certificate and
  key and a bearer token, delivers them to the child over its inherited stdin
  pipe, and records the leaf's SPKI SHA-256 (ADR 0021 decision 9).
- The client TLS plan for that child uses a `rustls` server-certificate
  verifier that accepts the handshake only when the presented leaf's SPKI
  SHA-256 equals the pin and the handshake signature verifies. It consults no
  root store and presents no client identity, and it does not fall back to the
  system store on a mismatch.
- A pin mismatch is a failed launch attempt: the host draws a new port, mints
  fresh material, and respawns within the launch deadline and attempt cap;
  exhausting them is an establish-time failure (`08001`).
- The pin is scoped to one child per spawn. It is held only in the launcher's
  state, is never a driver-key value, and is not reachable from a DSN, a
  connection string, or the environment. It is discarded when the child stops;
  a relaunch mints fresh material and a fresh pin.
- This is **not** the test-only trust seam of decision 11. The seam injects a
  root into a test build; the launch pin is compiled into the release DLL and
  trusts exactly the process the host started. The seam and the pin are
  independent, and a launch plan uses the pin even when the seam is compiled
  in.
- Operator-started loopback and remote endpoints are unchanged: they trust the
  Windows system store, and only that store.

## Alternatives considered

- **One opaque `transport.auth` blob.** Rejected: it cannot be validated at
  allocation, hides which material is missing, and makes redaction and
  precedence ambiguous.
- **A skip-verify or insecure key.** Rejected by ADR 0007 decision 4; such a
  key turns a deployment error into a silent downgrade.
- **Keeping `TransportTlsCa` as an optional PEM root bundle.** Rejected: it is
  a second trust model alongside the OS store, bypasses enterprise certificate
  policy, and makes the trust decision depend on a driver-key file. The system
  store already provides policy-driven distribution; a deployment that needs a
  private root installs it through OS policy (decision 2).
- **A hidden environment override or a production test key.** Rejected: it is
  reachable from production and defeats the single-source rule. The test seam
  is compiled out of the release build (decision 11).
- **Installing the test CA into the Windows Root store.** Rejected: it mutates
  global machine state, may require interactive consent for the Current User
  store, and leaves cleanup to the test. The default gate stays hermetic and
  side-effect free.
- **Skipping TLS verification or using plaintext in tests.** Rejected by ADR
  0007 decision 4; a test-only bypass also risks becoming a production path.
- **Running TLS conformance only in-process and dropping the DLL tier.**
  Rejected: it loses the FFI-boundary and separate-DLL coverage. The
  feature-gated test DLL keeps both tiers (decision 11).
- **Bearer token instead of mutual TLS for remote.** Accepted as one of the
  two client credentials (2026-12-16): the host always presents a credential
  and fails closed without one, and the sidecar's policy decides whether a
  token alone is sufficient for its listener. An unauthenticated host is still
  never reachable by configuration.
- **Keep mutual TLS mandatory for remote.** Rejected: it forced every remote
  deployment to provision a client certificate and key when a bearer token is
  the same caller identity for ADR 0007 §4a, and the sidecar already owns the
  stronger policy when it wants it.
- **Trust the launch certificate through the system store.** Rejected: it
  would require writing a file, importing a root, or weakening the store, and
  it does not bind trust to the specific child the host started.
- **Token in a protobuf envelope field.** Rejected: it changes the wire schema
  and `PROTOCOL_VERSION`, puts a secret in the message stream where redaction
  and logging are harder, and gRPC metadata is the transport-native place for
  it.
- **Plaintext loopback with a token.** Rejected: a local process can bind the
  endpoint and harvest the token; loopback still uses TLS, and loopback is not
  a trust boundary.
- **Environment-variable and literal token sources.** Rejected: an environment
  value is readable by same-user processes, and a literal in a machine-readable
  driver key is no more private; the file (with deployment ACLs) is the one
  source that satisfies the loopback rule. An inherited-handle bootstrap is
  rejected in v1 (decision 10). Keeping only the file also removes the
  precedence question.
- **An inherited-handle token bootstrap.** Rejected for v1: the gRPC-only host
  does not spawn or supervise the sidecar, so no parent process can pass a
  handle; the restricted-ACL file is the delivery mechanism (decision 10).
- **In-process credential reload or rotation.** Rejected: it would add a
  re-read or renegotiation path the read-once client does not have and would
  hide which environment is using which credential. Rotation is a new
  environment (decision 10).
- **Encrypted private keys with a driver-key or environment passphrase.**
  Rejected: the passphrase becomes the weakest secret-delivery channel, and a
  driver cannot prompt. v1 reads unencrypted PEM and the file ACL is the
  protection (decision 10).
- **Windows certificate-store selection.** Rejected for v1: it needs a
  selection rule and a private-key-access design, and PEM export covers the
  deployment. It remains a future decision (decision 10).
- **Auth keys in the registry.** Accepted by the registry-only configuration
  change (ADR 0007 decision 1a). Only paths and non-secret names go in the
  driver key; the certificate, key, and token contents stay in files, and
  trust roots come from the Windows system store (decision 2).
- **An `ipc.abort.grace.ms` key.** Rejected for v1: the abort sentinel makes
  `recv` return deterministically, so there is no grace window to tune
  (decision 6).

## Consequences and risks

- The authentication values are grpc-only; the gRPC-only flip removed pipe, so
  there is no pipe configuration to affect.
- A remote deployment must provision a server certificate that chains to the
  Windows system store and at least one client credential: a client
  certificate pair, a token in an ACL-restricted file, or both. A loopback
  deployment uses the same rule. A launch-mode deployment provisions no
  material at all: the host mints the token and the server certificate per
  spawn and pins the child (decision 12). A private or enterprise
  root is distributed to the machine store by OS policy, never named in the
  driver key.
- `TransportTlsCa` is no longer configuration. A stale value is an unknown
  value and ignored; a server certificate that does not chain to the system
  store fails closed at establish (`08001`). The failure is a deployment
  defect, not a reason to weaken trust.
- File-based material relies on deployment ACLs; the host can check
  readability but cannot enforce who else may read the file.
- No in-process rotation or reconnect means a revoked credential is recovered
  by opening a new environment after deployment tooling rotates the material,
  not by a retry (decision 10).
- Credential lifecycle is split: the host validates and reads once, the
  sidecar enforces, and issuance, distribution, and rotation ordering are
  deployment tooling (decision 10). No provisioning or rotation automation
  ships in this repository.
- The TLS conformance tiers use the feature-gated trust-root seam (decision
  11). The release DLL, its ODBC export table, and production behavior are
  unchanged; the seam is compiled only into a test artifact.
- The client-auth task implements the parsing and validation in
  `sdk/src/config.rs`, the TLS/token client in the gRPC transport, and the
  replacement of the host-only `IM001` branch in
  `sdk/src/odbc/ffi/env.rs`. The server SDK tasks implement the matching
  validation; a server that accepts a call without the required credential
  violates this ADR.
- Server trust uses the Windows system store in `sdk/src/ipc/grpc.rs`; the
  conformance fixture loads the feature-gated test trust seam, and the ABI,
  harness, gate, and script tiers build the test DLL explicitly. The release
  DLL and its ODBC export table are unchanged by the seam.
- `PROTOCOL_VERSION = 1` and the pipe wire format are unchanged.

## Implementation status

- **Host client, landed (`7-grpc-client-auth`).** The keys in decision 1,
  endpoint classification, the TLS/mTLS/token client, auth before dispatch,
  and the `08001`/`08S01` mapping are implemented in the default build. A
  `grpc` configuration without the required material fails allocation; it never
  degrades to an unauthenticated connection.
- **Server side (Rust), landed (`7-grpc-server-sdk-rust`).**
  `crates/flex-odbc-server` requires TLS, rejects an anonymous configuration,
  validates a configured bearer token on every call (including cancel) before
  dispatch, requires a client certificate when a client CA is configured, and
  never logs the token or key material. The Rust sample uses it.
- **End-to-end conformance, landed (`7-grpc-conformance`).** The harness
  proves the client contract end to end: a wrong token is an establish failure
  (`08001`), a missing loopback credential is `IM001`, mutual TLS without a
  client certificate is `08001`, and the in-process CSV session runs the
  lifecycle and golden tiers. The §6 abort guarantee is implemented by the
  `IpcError::Aborted` sentinel; there is no grace watchdog, which
  `7-grpc-abort-grace` retired.
- **Server side (C# and Java), landed (`7-grpc-server-sdks-csharp-java`).**
  Each sample implements the same server contract over a TLS-only listener:
  bearer-token and/or mutual-TLS authentication before dispatch, one session
  per channel, cancel interception, the 64 MiB bound, a bounded idle close,
  exactly-once cleanup, and stderr-only logging. The flag surface matches the
  Rust sample (`--tls-cert --tls-key [--client-ca] [--token-file]
  [--idle-timeout-ms]`).
- **Deployment guide, documented (`7-grpc-deployment-docs`).**
  [docs/developer/grpc-deployment.md](../developer/grpc-deployment.md) records the operator
  surface: the gRPC-only build, key reference, loopback and remote examples,
  endpoint and system-trust rules, provisioning, the credential lifecycle and
  rotation runbook, failure SQLSTATEs, and the timeout/idle policy. ADR 0007
  remains the parent decision for selector, framing, session fate, and the
  security model.
- **System trust only, landed (`7-grpc-system-trust`).** Decision 1
  removes `TransportTlsCa`; decision 2 makes the Windows system store the only
  server-trust source; decision 11 settles the test-only trust seam. The key is
  ignored as unknown configuration, the transport uses the native store
  unconditionally, the conformance fixture uses the feature-gated
  `test-trust-roots` seam, and the deployment guide, `BUILD.md`,
  `DEVELOPMENT.md`, and the sample READMEs describe the current surface.
- **Authorization decision point, landed (`7-grpc-authorization-policy`).**
  Decision 9's first item is implemented as ADR 0007 §4a: the server SDKs
  decide each governed request over the authenticated listener identity and
  request context, deny with SQLSTATE `42000`, and audit the decision to
  stderr without secrets. The host still never authorizes, and no wire field,
  capability bit, or SQLSTATE changed. Remote audit-log shipping remains
  operator-owned, and per-certificate caller identity is not adopted in v1.
- **Queued:** credential issuance, token and certificate distribution, and
  rotation ordering are deployment tooling outside this repository (decision
  10); the host contract for them is settled.
- **Launch-owned material, landed (`7-launch-owned-material`).** Decision 12
  adds the production launch-mode SPKI pin: the host mints the token and the
  ephemeral self-signed certificate per spawn, delivers them over the child's
  stdin, and verifies the child by the pinned leaf key with no system-store
  fallback. The same change drops `RemoteMutualTlsRequired`: every endpoint
  requires at least one client credential, a certificate pair or a bearer
  token (decision 2), and the sidecar's listener policy remains the authority.
