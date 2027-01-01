# gRPC auth-material hardening (Phase 7)

Task: `7-grpc-auth-material-hardening`. Branch:
`feat/grpc-auth-material-hardening`. Frozen contract for the coder; the
architect owns this file.

There is no ODBC entrypoint and no SQL Server capture. `task-tester` is not
applicable: no baseline scenario, `REQUIRED_SCENARIOS` change, or replay
assertion exists. The normative sources are ADR 0008 §2, §5, and §9, and
`docs/developer/grpc-deployment.md` ("Certificates and keys", "Failure SQLSTATEs"). The
oracle is the host tests below.

No `function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no export-table change, and no `proto/*.proto`
change. gRPC is the only transport, so no feature gate applies.

## Scope

- In scope: local validation that the configured client certificate and
  private key form a pair, at `SQLAllocHandle(ENV)`, so a mismatch is `IM001`
  and never reaches the TLS handshake; the explicit rotation rule (material is
  read once per environment and a changed file is picked up by the next
  environment); tests; the deployment/ADR/deferred documentation.
- Out of scope: encrypted private keys and passphrase sourcing (they need a
  separate ADR decision on where a passphrase comes from); certificate-store
  selection, provisioning, issuance, and rotation automation; token rotation
  or refresh; any skip-verify, insecure, cipher, ALPN, or plaintext mode; any
  change to server SDKs, the wire protocol, or the ODBC surface.

## Frozen design

### 1. Pair validation at allocation

`DriverConfig::grpc_client_plan` (`sdk/src/transport.rs`, the plan builder
called from `sdk/src/odbc/ffi/env.rs::alloc_env`) reads and validates the CA,
client chain, private key, and token today. Add one more check after the
client chain and key have been parsed and when both are configured (the
complete identity has already been enforced by `IncompleteTlsIdentity`):

- Parse the **leaf** certificate: the first certificate in the client chain
  file, which the contract already defines as leaf-first.
- Load the private key as a signing key with the same rustls crypto provider
  the transport uses (the workspace selects tonic's `tls-ring`, so the ring
  provider).
- Compare the leaf certificate's SubjectPublicKeyInfo with the signing key's
  public key. Equal means the pair matches.
- A mismatch is a new `ConfigError` variant
  `TlsIdentityMismatch { cert: PathBuf, key: PathBuf }` whose `Display` names
  both paths and nothing else, classified `IM001` in the exhaustive
  `ConfigError::sql_state` match.
- A key that the ring provider cannot load as a signing key (an unsupported
  algorithm) is also unusable material and is classified `IM001`, reported
  through the existing `InvalidTlsMaterial { path }` with the key path. It is
  not deferred to the handshake, because the handshake could never succeed
  with the transport's provider.

The check runs before any network I/O. `alloc_env` already stores a
`grpc_client_plan` error as a host-only environment with the error's SQLSTATE,
so a mismatch stores `IM001`; the connect entrypoints report `IM001`. It must
never surface as an establish-time `08001`. Do not add a second parser path,
a skip-verify escape, or a "warn and continue" branch.

Mechanism (preferred; confirm the exact API while implementing):

- Add `rustls` as a direct `flex-odbc` dependency pinned to the workspace's
  `0.23`, with `default-features = false` and the `ring` and `std` features,
  so the provider matches `tonic/tls-ring`. (It is already in the dependency
  graph through tonic; no new crate is downloaded.)
- Use `rustls`'s `SigningKey` / `ParsedCertificate` public-key (SPKI)
  accessors if they exist in 0.23.48. If they do not, report the API gap
  rather than weakening the check to a scheme-name comparison or skipping it;
  an equivalent SPKI comparison via a crate already in the graph is
  acceptable only if it compares the full public-key bytes.
- Do not compare by trying a handshake or by signing random data at
  allocation: that needs I/O or provider state and is not local validation.

### 2. Rotation semantics

Material continues to be read at every `SQLAllocHandle(ENV)` and never
reloaded in place. This is the explicit rotation rule:

- A new environment re-reads the files and gets the current material.
- An existing environment keeps the material it read; there is no reload,
  renegotiation, reconnect, or in-process rotation. A revoked or rotated
  credential is recovered by freeing the environment and allocating a new one.
- The pair check runs on every allocation, so a rotated, mismatched pair fails
  the new environment with `IM001`.

Encrypted keys and a passphrase source are **not** part of this slice: the
task note in the queue record and ADR 0008 decision 9 reserve the passphrase
source for its own ADR decision. Record that as an open deferred item rather
than adding a key.

### 3. Secret handling

Paths are not secrets and may appear in the mismatch message. PEM contents,
key bytes, the token, and the `Authorization` header must not appear in any
message, `Debug`, or log; the new variant carries only paths and the existing
`Secret` wrappers continue to hold the material.

## Required tests

All tests run under `--test-threads=1`. Tests build identities with the
existing `crate::test_certs::TlsIdentity` (two generations give a
certificate/key mismatch) and use `tempfile`.

### Plan builder (`sdk/src/transport.rs`, `mod tests::material`)

| Test | Contract |
|---|---|
| `mismatched_certificate_and_key_are_im001` | A chain from identity A with the key from identity B is `ConfigError::TlsIdentityMismatch`, `sql_state() == "IM001"`, and the message contains both paths but none of the PEM bytes. |
| `matching_certificate_and_key_resolve_the_plan` | The same identity's chain and key build the plan; its cert and key material are present. |
| `pair_check_uses_the_leaf_certificate` | A chain file with the matching leaf first and an unrelated certificate after it is accepted; a chain whose first certificate does not match the key is rejected. |
| `material_is_reread_at_the_next_allocation` | Build a plan from identity A, rewrite the chain/key files with identity B, build a second plan: the second plan holds B's bytes, so rotation is per-environment and not cached. |

### Environment allocation (`sdk/src/odbc/ffi/env.rs` tests)

| Test | Contract |
|---|---|
| `alloc_handle_env_mismatched_identity_stores_im001` | A `TestDriverKey` with a complete but mismatched cert/key pair at a valid endpoint allocates `SQLAllocHandle(ENV)` as `SQL_SUCCESS` with no sidecar installed and a stored failure of `IM001` whose message names the paths; a following `SQLConnect` on a DBC is `SQL_ERROR`/`IM001`, never `08001`. |

## Documentation to update (architect-owned in the fixture commit)

- `docs/developer/grpc-deployment.md`: "Certificates and keys" says a mismatched pair
  is detected at the handshake and is `08001`; change it to local detection at
  `SQLAllocHandle(ENV)` with `IM001`. Move cert/key mismatch from the `08001`
  row of "Failure SQLSTATEs" to the `IM001` row.
- `docs/adr/0008-grpc-auth.md` §2: state that the pair is validated locally at
  allocation and a mismatch is `IM001`; §5 is already correct. Decision 9
  keeps encrypted keys, the certificate store, provisioning, and rotation
  automation deferred.
- `docs/archive/deferred.md`: mark the 2026-12-07 "certificate/private-key mismatch is
  detected only at the TLS handshake" entry resolved by this task; keep
  encrypted private keys and passphrase sourcing open as needing an ADR
  decision, and keep rotation automation deferred.
- `docs/test-specs/phase-7/grpc-client-auth.md` §7 and "Deferred / risks": the
  note that a mismatch is not detected locally and surfaces as `08001` is
  superseded by this task.

## Gate

The default gate: `cargo fmt --all -- --check`, `cargo clippy --workspace
--all-targets -- -D warnings`, and `.\scripts\test.ps1`. While iterating, use
the affected suites only, quietly:
`cargo test -q -p flex-odbc --lib -- --test-threads=1` (or a narrower filter).

## Deferred / risks

- Encrypted private keys and a passphrase source require an ADR decision
  before code; they stay out of this slice.
- Certificate-store selection, provisioning, issuance, and rotation automation
  stay deferred (ADR 0008 decision 9).
- An unusual key algorithm the ring provider cannot load is `IM001`; a future
  provider change revisits that classification.
