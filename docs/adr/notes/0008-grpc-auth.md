# ADR 0008 notes — gRPC authentication material and configuration shape

Companion notes for [ADR 0008](../0008-grpc-auth.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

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
  [docs/developer/grpc-deployment.md](../../developer/grpc-deployment.md) records the operator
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
