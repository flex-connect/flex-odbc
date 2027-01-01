# ADR 0013: Protected credential storage and encrypted client secrets

- **Status:** Accepted (2026-12-11)
- **Implementation:** implemented — `sdk/src/secret.rs`, `sdk/src/redact.rs`, `sdk/src/oauth/protected_store.rs`
- **Date:** 2026-12-11
- **Deciders:** project owner (delegated to the task architect for queue task
  `8-oauth-encrypted-secrets-adr`)
- **Related:** ADR 0005 (DSN and setup dialog), ADR 0007 (gRPC transport),
  ADR 0008 (gRPC authentication material), ADR 0009 (data-source
  authentication), ADR 0011 (Windows integrated and certificate data-source
  authentication)
- **Amends:** ADR 0009 decision 10, whose save-password and encrypted-secret
  bullet now points here. No other decision changes; the redaction rules in
  ADR 0009 decision 9, the DSN rules in ADR 0005 §8, and ADR 0008 decision 10
  are reaffirmed, not revised.
- **Wire impact:** none. No proto field, no request/reply, no capability bit,
  no `PROTOCOL_VERSION` change.

## Context

The host already handles several kinds of secret, and each has a settled
lifetime:

- Connection-string and DSN values (`PWD`, `UID`, `OAuth2ClientSecret`,
  `OAuth2AccessToken`, `OAuth2RefreshToken`, `ApiKey`, and vendor keys) arrive
  per connect. `OAuth2ClientSecret` and the token values are held behind
  `Secret`, zeroized when dropped, and redacted from diagnostics, trace output,
  `Debug`, HTTP recordings, and the `SQLDriverConnect` `OutConnectionString`
  (ADR 0009 decision 9).
- ADR 0005 §8 forbids writing `PWD` or any schema property marked `secret` to
  the registry. A DSN persists no secret; the setup dialog masks secret fields
  and never stores them.
- ADR 0009 decision 6 adds one persistent credential artifact: a per-user
  DPAPI-protected file store for host-acquired OAuth2 tokens. It explicitly
  excludes client secrets, `PWD`, API keys, and literal tokens.
- ADR 0008 decision 10 accepts only an unencrypted PEM private key for
  host-to-sidecar mutual TLS; there is no passphrase source and no
  certificate-store selection.
- ADR 0011 (accepted 2026-12-11) owns certificate-based **data-source** authentication,
  including its own certificate-store questions. It is a separate layer.

ADR 0009 decision 10 and `docs/deferred.md` (2026-12-08) left open whether v1
should add (a) a passphrase-protected client-credential form (encrypted PEM/PFX
or an equivalent), (b) save-password / DSN secret persistence, and (c) Windows
Credential Manager or another protected credential store. The deferred entry's
condition was to choose a store only if a target requires one. No target has
been named: the samples, the conformance harness, and the documented
deployments supply credentials per connect.

The question this ADR settles: are those storage surfaces in scope, and if a
future target needs one, what threat model, storage location, key/passphrase
source, and connection-string or setup surface must it satisfy?

## Decision

### 1. v1 keeps credentials out of persistent storage

No save-password, no DSN secret persistence, no encrypted client-secret store,
no Windows Credential Manager integration, and no new host key in v1. A secret
is supplied per connect — in the connection string, in the application's own
memory, or by operator deployment tooling that hands it to the process. ADR
0005 §8 stands: the registry holds no secret.

Encrypting a secret at rest only helps when the plaintext must remain available
for an unattended connect. Without a named consumer, such a store adds an
attack surface and a key-management burden with no user. The status quo is
also easier to audit: every secret is either in the application's memory for
the life of the connection or in a deployment-owned file whose ACL is the
protection.

### 2. Transport private keys stay unencrypted PEM

ADR 0008 decision 10 is unchanged. The host reads an unencrypted PEM private
key (PKCS#8, PKCS#1, or SEC1) from a deployment-owned file with a restrictive
ACL, and accepts no passphrase from the driver key, an environment variable, or
a prompt. A passphrase stored beside the key it protects is not protection; the
file ACL is the protection and is the only delivery channel v1 supports. An
encrypted PEM or PFX with an unattended passphrase source is rejected for the
same reason. Certificate-store selection for data-source authentication remains
ADR 0011's decision, not this one.

### 3. Per-connect secrets keep their existing lifetimes

`OAuth2ClientSecret`, `PWD`, `ApiKey`, literal access tokens, and vendor secrets
remain in memory only, zeroized on drop where they are held in `Secret`, never
written to a DSN, the registry, or the token cache, and never logged or echoed.
The DPAPI token cache (ADR 0009 decision 6) stays the only persistent credential
artifact and continues to hold only host-acquired OAuth2 tokens.

### 4. Any future protected store must satisfy fixed constraints

Admitting a store requires a new ADR with a **named consumer** (a deployment or
product that cannot supply a per-connect secret). That ADR must explicitly
revise ADR 0005 §8 and this decision; a store added without revising them is a
silent weakening of the guard and is not allowed. The new ADR must specify:

- **Storage location.** A per-user, non-roaming directory beside the token
  cache, for example `%LOCALAPPDATA%\flex-odbc\credentials\`. Never ODBC.INI,
  the ODBCINST.INI driver key, HKLM, or the connection string.
- **Key/passphrase source.** The Windows user's DPAPI master key with user
  scope, a fixed application entropy value, and `CRYPTPROTECT_UI_FORBIDDEN`,
  mirroring ADR 0009 decision 6. No passphrase in the DSN, driver key,
  environment, or command line, and no prompt inside the driver. Windows
  Credential Manager is rejected for the reasons already recorded in ADR 0009
  decision 6: its 2,560-byte blob limit, user-visible and user-deletable entries,
  roaming-profile behavior, and no atomic per-entry replacement with metadata.
  A non-exportable certificate-store key is acceptable only if the surface
  names it explicitly and the certificate store enforces non-exportability.
- **Surface.** An explicit setup-schema property and/or connection-string
  keyword that names the stored credential. No silent fallback that reads a
  secret the application did not supply; no new default. The value is never
  echoed, never logged, and follows the ADR 0009 decision-9 redaction rules.
- **Failure behavior.** A missing, corrupt, or unauthorizable store is a miss or
  a no-op, never a failed connect and never a panic through the FFI guard.
- **Testability.** A test/deployment override root in the
  `FLEX_ODBC_OAUTH_CACHE_ROOT` style, a hermetic seam for the adapter, and no
  real credential in the default gate.

### 5. Threat model

This is the threat model v1 relies on; a future store must publish the same
table and justify any difference.

- **Protected:** another local user who lacks the user's DPAPI master key; an
  offline disk or backup copy of ciphertext that does not include the master
  key; casual file inspection; logs and diagnostics, which never contain a
  secret.
- **Not protected:** any process in the same user's security context, including
  the application itself, a debugger, and malware; an administrator who extracts
  the master key; a compromised authorization server or data source; a
  redirected `LocalAppData` or roamed DPAPI master keys; a backup that includes
  the master key.
- **Specific to any DSN-store design:** a system DSN is readable by every local
  user, so persisting a secret in it exposes the secret to the whole machine;
  a user DSN ties the secret to one profile and breaks shared and service
  accounts; and a DSN is commonly copied between machines, where a DPAPI
  ciphertext becomes useless or, with a roamed key, decryptable elsewhere.
- **Residual risk accepted in v1:** a secret supplied in the connection string
  is readable by same-user processes and by anything that can read the
  application's memory. This ADR does not widen that exposure; it declines to
  add a second, longer-lived copy.

### 6. No new surface

v1 adds no connection-string key, no setup-schema property, no registry value,
no environment variable, and no wire field for credential storage. The setup
dialog continues to mask secret fields and to write none of them.

## Consequences

### Positive

- The existing invariants are preserved and explicitly reaffirmed: no secret in
  a DSN, no secret in the registry, no new key-management surface, and no
  credential that outlives the process except host-acquired OAuth2 tokens.
- There is no store whose protection could be misunderstood as stronger than it
  is; the threat model above is the honest one for a same-user threat.
- No wire or configuration change, so the protocol version and the discovery
  contract are untouched.

### Negative

- An unattended deployment must hand the process a secret at connect time from
  deployment tooling (an ACL-restricted file, an environment variable managed
  by the service, or a secrets agent). A consumer that demands a
  "save password" checkbox needs a future ADR.
- The driver cannot offer the convenience of a persisted DSN secret; that cost
  is deliberate and is the same trade ADR 0005 already made.

### Neutral

- ADR 0009 decision 10 now points here, and `docs/roadmap.md`,
  `docs/odbc-support.md`, and `docs/deferred.md` name this decision.

## Alternatives considered

- **Add a DPAPI user-scope store for DSN secrets now.** Rejected for v1: no
  consumer requires it; a user-scope key breaks shared and service accounts; a
  system DSN is machine-readable regardless; and the store would need a new
  setup and connection-string surface that no target has asked for.
- **Windows Credential Manager.** Rejected for the reasons ADR 0009 decision 6
  records (size limit, user-visible entries, roaming, no atomic metadata).
- **Passphrase-encrypted PEM/PFX with a driver-key or environment passphrase.**
  Rejected: the passphrase becomes the weakest secret-delivery channel and sits
  beside the key it protects; ADR 0008 decision 10 already rejected it.
- **Plaintext secret in a DSN or the registry.** Rejected: violates ADR 0005 §8
  and exposes a system DSN secret to every local user.
- **Prompt for a passphrase at connect time.** Rejected: not an ODBC surface,
  breaks unattended scenarios, and duplicates the application's own credential
  UI.
- **Store the OAuth2 client secret in the existing token cache.** Rejected: the
  cache's partition key already includes a hash of the client secret, so storing
  the secret there would add a plaintext-adjacent copy with no new capability;
  ADR 0009 decision 6 explicitly excludes it.

## Follow-ups

- None in v1. The deferred entry stays closed until a named consumer appears.
- If a store is admitted later: reuse the protected-store seam and test-override
  pattern from ADR 0009 decision 6, publish its threat model, and update the
  setup schema, `docs/odbc-support.md`, and the DSN rules in the same change.

## References

- ADR 0005 — DSN and setup dialog, §2 (v1 scope) and §8 (persistence).
- ADR 0008 — gRPC authentication material, decision 10.4 (encrypted private
  keys and passphrases).
- ADR 0009 — data-source authentication, decision 6 (persistent cache and
  threat model), decision 9 (redaction), decision 10 (deferred items).
- ADR 0011 — Windows integrated and certificate data-source authentication
  (accepted 2026-12-11; owns certificate-store selection for data-source auth).
- DPAPI: https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata,
  https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata
