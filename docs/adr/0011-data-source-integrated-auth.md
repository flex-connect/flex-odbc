# ADR 0011: Windows integrated and certificate data-source authentication

- **Status:** Accepted (2026-12-11); the integrated family is implemented and
  the certificate family is still deferred (see Implementation status)
- **Implementation:** implemented — `sdk/src/odbc/auth/material.rs`, `sdk/src/odbc/auth.rs`
- **Date:** 2026-12-09
- **Deciders:** project owner (delegated to the task architect for queue task
  `8-auth-integrated-cert-adr`)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (IPC concurrency,
  deadlines, cancellation), ADR 0003 (ODBC object model), ADR 0005 (DSN and
  setup dialog), ADR 0007 (gRPC transport), ADR 0008 (gRPC authentication
  material), ADR 0009 (data-source authentication)
- **Amends:** ADR 0009 decision 1 (adds two families and their precedence),
  decision 4 (auth-config methods and required values), decision 7
  (completion-mode policy for integrated authentication), decision 8
  (SQLSTATEs), decision 9 (redaction), and decision 10 (removes two deferred
  items). The six existing families and their inference rules are unchanged.
- **Layer:** This ADR is the data-source layer. ADR 0008 authenticates the
  host to the sidecar over gRPC; this ADR authenticates the sidecar to the data
  source. They are independent and may be combined. ADR 0008's mutual TLS
  rules, PEM-only transport material, and host-only `IM001` behavior are
  unchanged.
- **Wire impact:** additive to protocol version 1. `AuthMaterial` gains
  `integrated = 7` and `certificate = 8`; `AuthMethod` gains
  `AUTH_METHOD_INTEGRATED = 7` and `AUTH_METHOD_CERTIFICATE = 8`; the `hello`
  handshake gains `supports_integrated_auth = 9` and
  `supports_certificate_auth = 10` in both directions; field `7` is already
  reserved by ADR 0009 decision 6 for `supports_auth_refresh`, and field `8` is
  the SQLBindParameter `supports_output_parameters` bit. No new request/reply
  exchange, no existing field change, and no `PROTOCOL_VERSION` bump.

## Context

ADR 0009 froze the data-source authentication contract for anonymous, Basic,
UID-only, bearer, API-key, and OAuth2 credentials, and deferred two enterprise
families (decision 10): Windows integrated authentication
(`Trusted_Connection`/SSPI) and certificate-based data-source authentication.
Both are needed before a driver can connect to a data source that does not
accept a password.

The constraints are the same as ADR 0009. The host is the trusted component:
it runs in the application's process, owns the connection string and the DSN,
decides policy, and can show UI. The sidecar is the data-source adapter: it
owns the data-source protocol and TLS connection, may be written in any
language, and may run on the same machine (the loopback deployment) or behind
gRPC on another machine (ADR 0007).

Two properties make these families different from the material families in
ADR 0009:

- **Integrated authentication is a multi-round security exchange, not a
  value.** SSPI produces a token that the data source may challenge, requiring
  another token, until the exchange completes. The exchange is interleaved
  with the data-source protocol (for example, the TDS login packet), so only
  the component that speaks that protocol can drive it.
- **Certificate authentication is a key operation, not a value.** The data
  source's TLS handshake needs the private key. The key is long-lived and may
  be non-exportable; it should not be copied into a process that does not need
  it.

This ADR therefore keeps the ADR 0009 split — policy and selection in the host,
application in the sidecar — and assigns the SSPI exchange to the sidecar,
which owns the data-source protocol, while the host decides whether integrated
authentication is allowed, whether the sidecar may prompt, and which
certificate reference to use.

## Decisions

### 1. Family inference and precedence

There is still no `Authentication`, `AuthType`, `AuthMethod`, or `AuthMode`
selector. The two new families are inferred from their own keys, and the
existing six families and their keys are unchanged.

Families, highest precedence first:

| Precedence | Family | Defining condition | Material |
|---|---|---|---|
| 1 | Integrated | `Trusted_Connection` or `Integrated Security` is truthy | `IntegratedAuth` |
| 2 | Certificate | any `Certificate*` key | `CertificateAuth` |
| 3 | OAuth2 | any `OAuth2*` key | `OAuth2Auth` |
| 4 | API key | `ApiKey` or `ApiKeyName` | `ApiKeyAuth` |
| 5 | Bearer | `AccessToken` | `BearerAuth` |
| 6 | Basic | `UID` and `PWD` both present | `BasicAuth` |
| 7 | UID-only | `UID` present and `PWD` absent | `UidOnlyAuth` |
| 8 | Anonymous | no credential key | `AnonymousAuth` |

Integrated keys:

| Key | Value | Meaning |
|---|---|---|
| `Trusted_Connection` | `yes`, `true`, `sspi`, `1` (case-insensitive) | select integrated |
| `Trusted_Connection` | `no`, `false`, `0`, empty | not a selector; ignored |
| `Integrated Security` | the same tokens | SQL Server spelling; same meaning |

Rules:

- Values are compared case-insensitively after trimming ASCII whitespace. Any
  other value of a recognized key is `IM001`: a typo must not fall through to
  a weaker family.
- A falsey value alone is not a selector and does not count as a credential
  key, so `Trusted_Connection=no;UID=...;PWD=...` is Basic. If one key is
  truthy and the other is present with a falsey value
  (`Trusted_Connection=yes;Integrated Security=no`), the two keys disagree and
  the string is `IM001`; if both are truthy, they agree on integrated; if both
  are falsey or empty, both are ignored.
- **Integrated and certificate are peer identity selectors.** If both are
  selected, the string is `IM001`: the driver does not choose one identity
  over the other, and the v1 wire shape carries exactly one family. This is
  the only new precedence exception. The existing rule that lower-precedence
  families are ignored (ADR 0009 decision 1) still applies to the material
  families: `Trusted_Connection=yes;UID=...;PWD=...` is integrated and the
  password is ignored, and `Trusted_Connection=yes;OAuth2AccessToken=...` is
  integrated with the host-side OAuth2 key ignored (a sidecar-owned OAuth2
  provider key such as `OAuth2ClientId` is `IM001` before inference, ADR 0009
  decision 2). The host does not copy an ignored
  family's values into `AuthMaterial`; the connection string is still
  forwarded unchanged (ADR 0009 decisions 3 and 9), so a literal value such
  as `PWD` remains in that string, is never logged, and is never used.
- A selected family with a missing or invalid required key is `IM001`; the
  host does not fall through to a lower family.
- A vendor `Authentication=...` key remains unknown and forwarded; it does not
  select a family.

### 2. Host/sidecar split

- **The sidecar owns the SSPI exchange.** It calls the Windows security
  package (`AcquireCredentialsHandle`/`InitializeSecurityContext` on the
  client side), sends and receives the data source's tokens as part of its own
  protocol, and zeroizes the tokens after use. The host sends one
  `IntegratedAuth` marker on `connect` and never sees an SSPI token. This is a
  deliberate departure from ADR 0009's general "acquisition in the host" rule,
  because SSPI is a multi-round exchange inside the data-source protocol, and
  a host-driven token loop would require the host to understand the
  data-source's framing and a new synchronous request/reply for every round.
- **The host owns integrated-auth policy.** It decides whether integrated
  authentication is selected (the keys), whether the sidecar may show the OS
  credential prompt (the completion mode, decision 5), and when the connect is
  cancelled or times out. The host never collects a Windows password itself
  and never performs SSPI.
- **The host owns certificate selection.** It parses and validates the
  selector keys, chooses the store or file source, and sends the reference in
  `CertificateAuth`. The sidecar resolves the reference on its own host and
  performs the TLS handshake. The host does not read, export, or forward the
  private key.
- **The sidecar owns certificate application.** The certificate is the
  sidecar's TLS client identity to the data source. The sidecar loads the key
  from its local store or file, presents the chain, and drops the key material
  after the handshake.
- **Identity is the sidecar process's identity.** Integrated authentication
  authenticates the Windows identity under which the sidecar runs. In the
  loopback deployment the sidecar is started for the host and normally runs as
  the same interactive user, so the application user and the sidecar identity
  coincide. A sidecar run as a service account authenticates as that account;
  a remote sidecar authenticates as its own service identity. Delegating the
  host user's identity to a remote sidecar (Kerberos constrained delegation,
  S4U, or impersonation) is out of scope (decision 10). A deployment that
  needs the user's identity across machines must run the sidecar locally.
- **The sidecar is trusted to honor the policy flag.** The host↔sidecar
  channel is trusted (ADR 0007/0008), and a sidecar that ignores `allow_ui` is
  out of scope. The flag is a contract, not a sandbox.

### 3. `AuthMaterial` wire shape

`ConnectRequest.auth` (ADR 0009 decision 3) gains two oneof arms. When `auth`
is present it remains authoritative; the sidecar must not parse credential
keys out of `connection_string`.

```proto
message AuthMaterial {
    oneof kind {
        AnonymousAuth anonymous = 1;
        BasicAuth basic = 2;
        UidOnlyAuth uid_only = 3;
        BearerAuth bearer = 4;
        ApiKeyAuth api_key = 5;
        OAuth2Auth oauth2 = 6;
        IntegratedAuth integrated = 7;      // new
        CertificateAuth certificate = 8;    // new
    }
}

message IntegratedAuth {
    // True when the host's completion mode permits the sidecar to show the
    // OS credential prompt. False for SQL_DRIVER_NOPROMPT and SQLConnect.
    bool allow_ui = 1;
}

message CertificateAuth {
    oneof source {
        StoreCertificate store = 1;
        FileCertificate file = 2;
    }
}

message StoreCertificate {
    CertificateStore store = 1;   // UNSPECIFIED means CURRENT_USER
    string thumbprint = 2;        // 40 hex digits, SHA-1, spaces ignored
}

message FileCertificate {
    string certificate_file = 1;  // absolute sidecar-local path
    string key_file = 2;          // optional absolute sidecar-local PEM key path
    string password = 3;          // optional; secret; never logged
}

enum CertificateStore {
    CERTIFICATE_STORE_UNSPECIFIED = 0;
    CERTIFICATE_STORE_CURRENT_USER = 1;
    CERTIFICATE_STORE_LOCAL_MACHINE = 2;
}
```

- Exactly one `kind` is set. `IntegratedAuth` has no required field.
  `CertificateAuth` must set exactly one `source`; both or neither is a
  protocol error (`HY000`) at the sidecar, and the host rejects the same
  condition with `IM001` before sending.
- `FileCertificate.password` is the only new secret on the wire. It is held
  behind `Secret` in the host, zeroized by the sidecar after use, and never
  logged. The private key itself never crosses the wire (decision 6).
- `StoreCertificate.thumbprint` is a public identifier, not a secret;
  diagnostics still name the key, not the value.
- The connection string is still forwarded unchanged. It may contain
  `Trusted_Connection`, `Integrated Security`, or `Certificate*` keys,
  including `CertificatePassword`; the sidecar must not log it.

### 4. Capability negotiation; no new exchange

```proto
message HelloRequest {
    // existing fields 1-6; field 7 is ADR 0009's supports_auth_refresh,
    // field 8 is supports_output_parameters
    bool supports_integrated_auth = 9;   // host can send IntegratedAuth
    bool supports_certificate_auth = 10; // host can send CertificateAuth
}
message HelloResponse {
    // existing fields 1-6; field 7 is ADR 0009's supports_auth_refresh,
    // field 8 is supports_output_parameters
    bool supports_integrated_auth = 9;   // sidecar can run SSPI
    bool supports_certificate_auth = 10; // sidecar can load a certificate
}
```

- The new bits are meaningful only when `supports_auth_material` is set; a bit
  set without `supports_auth_material` is ignored, matching the existing
  `supports_auth_config` rule.
- The host sends `IntegratedAuth` only when the sidecar advertises
  `supports_integrated_auth`, and `CertificateAuth` only when it advertises
  `supports_certificate_auth`. Otherwise the inferred family is `IM001` (the
  sidecar cannot receive it), matching the ADR 0009 rule for a material family
  without `supports_auth_material`.
- **No new request/reply exchange is needed for multi-round SSPI.** The rounds
  are between the sidecar and the data source; the host sends one marker and
  waits for the existing `connect` reply. A future design that moves SSPI
  token production into the host would need an `auth_token` request/reply and
  a new capability bit; that is explicitly not part of v1 (decision 10).
- No new exchange is needed for certificate selection. The host sends a
  reference; the sidecar resolves it locally. A connect-time certificate
  picker would need certificate enumeration metadata and is deferred.

### 5. Integrated authentication: SSPI, consent, and prompting

- The sidecar runs the client SSPI exchange with the data source's native
  mechanism. For SQL Server that is `Negotiate` (Kerberos, falling back to
  NTLM); the security package and the target SPN are the sidecar's
  responsibility, derived from the data-source endpoint. The host has no
  package or SPN key in v1.
- **`allow_ui` is the host's consent policy.** `SQLConnect` and
  `SQL_DRIVER_NOPROMPT` set `allow_ui = false`; `SQL_DRIVER_PROMPT`,
  `SQL_DRIVER_COMPLETE`, and `SQL_DRIVER_COMPLETE_REQUIRED` set
  `allow_ui = true`.
  - With `allow_ui = false`, the sidecar uses only the ambient identity and
    never displays UI. If the ambient identity is insufficient, the connect
    fails with `SQL_ERROR`/`28000` and a diagnostic saying interactive consent
    is required. A background service therefore uses the service identity, a
    certificate, or an explicit material family.
  - With `allow_ui = true`, the sidecar may show the Windows credential prompt
    as part of the SSPI exchange (for example, `SspiPromptForCredentials`).
    The entered credentials are used only for that exchange, are zeroized,
    never cross the wire, and are never logged. The host does not show the
    dialog itself; the dialog is the security package's, and the host owns the
    policy that permits it.
  - A sidecar that cannot display the prompt (non-interactive session, no
    desktop) fails with `SQL_ERROR`/`HY000`. A user who cancels the prompt
    returns `SQL_NO_DATA` with no SQLSTATE, following the reference's rule
    that a cancelled driver-presented dialog returns `SQL_NO_DATA`: the
    sidecar sets `OperationResponse.status = OPERATION_STATUS_NO_DATA` and the
    host returns `SQL_NO_DATA`. Prompted credentials the data source rejects
    are `SQL_ERROR`/`28000`.
- Interactive integrated authentication is meaningful only for a local
  sidecar on the user's desktop. A remote sidecar that prompts would prompt on
  the server; a remote deployment should use `SQL_DRIVER_NOPROMPT` and a
  service identity, or certificate authentication.
- The connect is bounded by `SQL_ATTR_LOGIN_TIMEOUT` like any other connect;
  expiry is `SQL_ERROR`/`HYT00` (ADR 0007). A host
  `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during the exchange follows ADR 0009
  decision 11: `SQL_ERROR`/`HY008` when the sidecar advertised
  `supports_cancel`, and `SQL_ERROR`/`HYC00` with no frame and the original
  deadline otherwise. The sidecar attempts to abort the SSPI exchange and
  dismiss any prompt it owns.
- The data source rejects an identity after a completed exchange with
  `SQL_ERROR`/`28000`. A failure inside the exchange because the data-source
  connection or TLS broke is `SQL_ERROR`/`08001`. A malformed token or an
  unexpected SSPI state is `SQL_ERROR`/`HY000`.

### 6. Certificate sources and key protection

Certificate selection is expressed by keys; the host validates the grammar and
sends the reference, and the sidecar resolves it on its own host.

| Key | Required | Meaning |
|---|---|---|
| `CertificateStore` | no | `CurrentUser` (default) or `LocalMachine`; the `My` store only |
| `CertificateThumbprint` | conditional | SHA-1 thumbprint, 40 hex digits after removing spaces, case-insensitive; store source |
| `CertificateFile` | conditional | absolute sidecar-local path to a PKCS#12 (`.pfx`/`.p12`) or PEM certificate chain; file source |
| `CertificateKeyFile` | conditional | absolute sidecar-local PEM private key path; file source only; required when the certificate file does not contain the key |
| `CertificatePassword` | no | passphrase for an encrypted PKCS#12 or PEM key; secret; file source only |

- `CertificateThumbprint` and `CertificateFile` are mutually exclusive and
  exactly one is required. `CertificateStore` is allowed only with
  `CertificateThumbprint`; `CertificateKeyFile` and `CertificatePassword` only
  with `CertificateFile`. `CertificateStore` alone, or any other incomplete
  or contradictory combination, is `IM001`. A thumbprint that is not 40 hex
  digits after removing spaces is `IM001`.
- A relative `CertificateFile`/`CertificateKeyFile` path is `IM001`; the path
  must be absolute and is resolved on the sidecar host, not the host's
  filesystem. This is what makes the contract work for a remote sidecar: the
  operator provisions the file or store on the sidecar machine, and the host
  only names it.
- **Store source.** The sidecar looks up the thumbprint in `CurrentUser\My`
  or `LocalMachine\My`. No match, more than one match, or a match without a
  private key is `IM001`. The sidecar uses the key through CNG/
  `CryptAcquireCertificatePrivateKey` without exporting it; a non-exportable
  key is the preferred protection. The certificate chain is built from the
  store.
- **File source.** The sidecar reads the PKCS#12 or PEM material. A PKCS#12
  container and an encrypted PEM key require `CertificatePassword`; a wrong or
  missing passphrase, an unreadable or malformed file, a missing private key,
  or a certificate/key mismatch is `IM001`. A key-bearing file (the PEM key
  file, or a PKCS#12 container without a passphrase) that the DACL on Windows
  exposes to `Everyone`, `Users`, or `Authenticated Users` is `IM001`; it must
  be restricted to the sidecar's identity, `Administrators`, and `SYSTEM`.
  The sidecar does not copy the key into a cache and drops it after the
  handshake.
- **The private key never crosses the wire.** The host sends a store
  thumbprint or a sidecar-local path, never key bytes. The only new secret on
  the wire is an optional `CertificatePassword`, which unlocks a file the
  sidecar already holds.
- **Server trust is unchanged.** The sidecar validates the data source's
  server certificate against the Windows system trust store; a custom
  data-source CA is deferred (decision 10). Certificate authentication here is
  the client identity, not a replacement for server validation.
- Certificate rotation or replacement requires a new connection; there is no
  reload path in v1.
- The certificate family carries one credential. A data source that requires
  a client certificate and a separate user/password is not representable in v1
  and is deferred; the host does not silently combine families.
- A follow-up implementation will mark `CertificatePassword` as `secret` in
  the setup schema so a DSN does not persist it (ADR 0005). This ADR does not
  change the schema.

### 7. Auth-config merge

ADR 0009 decision 4's exchange gains two `AuthMethod` values:

```proto
enum AuthMethod {
    // existing values 0-6
    AUTH_METHOD_INTEGRATED = 7;
    AUTH_METHOD_CERTIFICATE = 8;
}
```

- A sidecar may list either family in `methods` and may set either as
  `required`. An empty `methods` list still means no auth configuration.
- If the application supplied no family key (the anonymous candidate) and the
  sidecar sets `required = AUTH_METHOD_INTEGRATED`, the host selects
  integrated, sends `IntegratedAuth`, and applies the completion-mode policy.
  No material is acquired.
- If the sidecar sets `required = AUTH_METHOD_CERTIFICATE` and the application
  supplied no certificate selector, the host cannot acquire one: v1 has no
  connect-time picker, so the connect fails with `IM001` and a diagnostic
  naming `CertificateThumbprint` and `CertificateFile`. If a selector is
  present, the host validates it and sends it.
- Explicit connection-string/DSN keys always win. If the application supplied
  a different family and the sidecar does not accept it, the existing rule
  applies: the sidecar rejects the connect with `28000` and the host does not
  switch families.
- If the sidecar requires integrated or certificate but does not advertise the
  matching hello bit, the host fails with `IM001` (the sidecar cannot receive
  it).
- The exchange remains advisory for acquisition and authoritative for the
  sidecar's acceptance; the sidecar validates the material it receives on
  `connect`.

### 8. SQLSTATE mapping

This table extends ADR 0009 decision 8. The existing rows are unchanged.

| Condition | SQLSTATE |
|---|---|
| Host configuration defect: an invalid `Trusted_Connection`/`Integrated Security` value, conflicting truthiness across the two keys, integrated and certificate both selected, an incomplete or contradictory certificate selector (no source, both sources, store with a file source, key file or password without a file, relative path, malformed thumbprint), a selected family the sidecar did not advertise, or a sidecar `required = CERTIFICATE` with no selection | `IM001` |
| Sidecar cannot run SSPI (no security package, unsupported platform) or cannot load the certificate material (missing/unreadable file, no matching thumbprint, no private key, certificate/key mismatch, wrong or missing passphrase, insecure key-file DACL, malformed PKCS#12/PEM) | `IM001` |
| `allow_ui = false` and the ambient identity is insufficient; prompted credentials are rejected | `28000` |
| The user cancels the SSPI credential prompt | `SQL_NO_DATA` return code, no SQLSTATE (the reference's dialog-cancel rule; the sidecar sets `OPERATION_STATUS_NO_DATA`) |
| The data source rejects the integrated identity or the certificate principal after a completed TLS handshake | `28000` |
| The data source rejects the client certificate during the TLS handshake, or the data-source connection or TLS breaks during the exchange | `08001` |
| Malformed `AuthMaterial` (both or neither certificate source, an unexpected oneof arm, a relative path on the wire) | `HY000` |
| The sidecar cannot display a prompt that the host allowed | `HY000` |
| A malformed SSPI token or an unexpected security-package state | `HY000` |
| Connect timeout (`SQL_ATTR_LOGIN_TIMEOUT`) | `HYT00` |
| Host `SQLCancelHandle(SQL_HANDLE_DBC, ...)` during the connect | `HY008` when the sidecar advertised `supports_cancel`; `HYC00` with no frame otherwise (ADR 0009 decision 11) |
| The credential or certificate is rejected on a later operation (mid-session) | `28000` on that call |

`IM001` remains the repo's state for a configuration defect (ADR 0008 §5,
ADR 0009 decision 8); `28000` is the data source rejecting an identity;
`08001` is a connection-establishment or TLS failure; `HY008` is cancellation;
`HYT00` is the login deadline (ADR 0007).

### 9. Secret handling and redaction

- `IntegratedAuth` carries no secret. SSPI tokens, the target SPN, the
  prompted user name, and any credential the prompt collects are held only by
  the sidecar for the exchange, zeroized after use, and never logged or placed
  in a diagnostic. A wire trace shows only the `integrated` variant and
  `allow_ui`.
- `CertificateAuth` carries a store thumbprint or a sidecar-local path, and
  optionally a passphrase. The thumbprint and path are not secrets, but
  diagnostics name the key (`CertificateThumbprint`, `CertificateFile`,
  `CertificateKeyFile`, `CertificatePassword`) and never echo the path or
  value. The passphrase is held behind `Secret`, zeroized by the sidecar, and
  never logged.
- The private key is never exported by the host and never crosses the wire.
  The sidecar does not log key bytes, the PKCS#12 or PEM contents, or the TLS
  handshake's certificate material.
- The connection-string redaction list in ADR 0009 decision 9 gains
  `CertificatePassword`. `Trusted_Connection` and `Integrated Security` are
  not secrets and may appear in a trace.
- The `SQLDriverConnect` `OutConnectionString` echo keeps ADR 0005's rule:
  `CertificatePassword` is echoed only when the application supplied it, and
  is never logged.

**Security model.** The host is trusted and runs in the application's process;
the sidecar is a trusted data-source adapter, and the host↔sidecar channel is
trusted (ADR 0007/0008). Integrated authentication delegates the exchange to
the sidecar and therefore authenticates the sidecar's Windows identity; it
does not grant the sidecar the host user's identity on another machine, and
there is no delegation, impersonation, or S4U. Certificate authentication
keeps the private key on the sidecar's host and sends only a selector and an
optional passphrase; a store key is used without being exported, and a file
key must be ACL-restricted. Neither family falls back to a weaker credential: a
configuration defect is `IM001`, a rejected identity is `28000`, and a broken
establishment is `08001`.

### 10. Deferred

- Host-owned SSPI token production and an `auth_token` request/reply for
  multi-round tokens. v1 keeps the exchange in the sidecar; moving it to the
  host would add a new exchange and couple the host to the data-source
  protocol.
- A connect-time certificate picker and certificate enumeration over
  `auth_config`. v1 uses explicit keys and no prompt.
- Certificate selection by subject or issuer; v1 accepts a thumbprint or a
  file.
- A custom CA or revocation policy for the data-source server certificate;
  v1 uses the Windows system trust store.
- Combined client-certificate plus user/password authentication; the oneof
  carries one family.
- Kerberos delegation, S4U, impersonation, explicit SPN/package selection, and
  integrated authentication from a remote sidecar as the host user.
- Certificate rotation or reload without a new connection; encrypted-key
  passphrase sourcing from anything other than the literal
  `CertificatePassword` key (no file, environment, or Credential Manager
  source).
- Certificate-store selection for the host→sidecar transport. ADR 0008
  remains PEM-only; this ADR's store selection is data-source-only.

## Alternatives considered

- **Host-owned SSPI with a new multi-round exchange.** Rejected for v1: the
  host would need to understand the data-source login framing, or the sidecar
  would have to pause mid-protocol for every token, adding a new synchronous
  request/reply and a new capability bit for a Windows-only feature. The
  sidecar already owns the protocol, and SSPI is available to a Windows
  sidecar in its own language runtime.
- **Sidecar-owned certificate selection with no host keys.** Rejected: the
  host owns the DSN and the policy; a sidecar-local configuration file would
  be a second source of truth and would make the connection string unable to
  name the identity.
- **Sending the private key to the sidecar.** Rejected: it widens the secret
  surface, defeats non-exportable store keys, and is unnecessary because the
  sidecar can resolve a reference on its own host.
- **A generic `Authentication=` selector.** Rejected for the same reasons as
  ADR 0009: it duplicates the family-specific keys, creates two sources of
  truth, and makes precedence and redaction ambiguous.
- **Silently preferring one identity when both integrated and certificate are
  selected.** Rejected: they are peer identity selectors and the v1 oneof
  carries one; picking one could authenticate with an identity the
  application did not intend.
- **A certificate-store-only v1.** Rejected: a remote sidecar or a non-Windows
  sidecar cannot read the host's store, and file-based provisioning is needed
  for those deployments.
- **Prompting for a certificate at connect.** Rejected for v1: it needs
  certificate enumeration over the wire and a remote-sidecar story; explicit
  keys are sufficient and fail closed.
- **An insecure or skip-verify mode for the data-source TLS.** Rejected, as in
  ADR 0008: the server certificate is always validated against the system
  trust store.
- **Falling through to Basic or anonymous when integrated or certificate
  authentication fails.** Rejected: it hides a configuration error and can
  authenticate with a weaker credential than the application intended.

## Consequences and risks

- The additions are additive and capability-gated. An existing sidecar that
  advertises neither new bit never receives the new arms, and the six existing
  families are unchanged.
- Integrated authentication requires a Windows sidecar that can call SSPI,
  and it authenticates the sidecar's identity, not necessarily the application
  user's. The loopback deployment makes them coincide; a remote or service
  deployment must plan for the service identity, and user-identity delegation
  is out of scope.
- The host now trusts the sidecar to honor `allow_ui`. A sidecar that prompts
  when it was told not to is a contract violation, not a host-enforced
  boundary.
- Certificate authentication moves key handling to the sidecar's host. A
  remote sidecar needs the certificate and key provisioned on that machine;
  the host cannot validate the sidecar's filesystem or store, so a bad
  reference is discovered at connect as `IM001`.
- The private key never crosses the wire, but an optional
  `CertificatePassword` does. A deployment that cannot accept a passphrase on
  the host→sidecar channel should use the Windows store or an ACL-protected
  unencrypted key.
- Inference precedence is a compatibility contract: a string that carries
  both a new selector and another family's keys resolves to the selector, and
  the other keys are ignored. A string that carries both new selectors is
  `IM001`.
- `PROTOCOL_VERSION = 1`, the gRPC transport, and the ADR 0008 transport-auth
  material are unchanged.

## References

- ODBC Programmer's Reference, `SQLDriverConnect` (completion modes,
  connection-string grammar, SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqldriverconnect-function?view=sql-server-ver17
- ODBC Programmer's Reference, `SQLConnect` (UID/PWD arguments and SQLSTATEs):
  https://learn.microsoft.com/en-us/sql/odbc/reference/syntax/sqlconnect-function?view=sql-server-ver17
- ODBC error codes (`28000`, `08001`, `HY000`, `HY008`, `HYT00`, `IM001`):
  https://learn.microsoft.com/en-us/sql/odbc/reference/appendixes/appendix-a-odbc-error-codes?view=sql-server-ver17
- ADR 0009 (data-source authentication), ADR 0008 (gRPC authentication
  material), ADR 0007 (gRPC transport and deadlines), ADR 0005 (DSN and
  connection-string grammar).
- Windows SSPI: `AcquireCredentialsHandle`, `InitializeSecurityContext`,
  `SspiPromptForCredentials`:
  https://learn.microsoft.com/en-us/windows/win32/api/sspi/nf-sspi-acquirecredentialshandlea,
  https://learn.microsoft.com/en-us/windows/win32/api/sspi/nf-sspi-initializesecuritycontexta,
  https://learn.microsoft.com/en-us/windows/win32/api/sspi/nf-sspi-sspipromptforcredentialsw
- Windows certificate APIs: `CertFindCertificateInStore` and
  `CryptAcquireCertificatePrivateKey`:
  https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-certfindcertificateinstore,
  https://learn.microsoft.com/en-us/windows/win32/api/wincrypt/nf-wincrypt-cryptacquirecertificateprivatekey
- RFC 5280 (X.509 certificates) and RFC 7292 (PKCS#12).

## Implementation status

- **Accepted 2026-12-11. The integrated family is implemented; the certificate
  family is deferred.** Queue task `8-oauth-integrated-auth` landed the
  integrated half: `AuthMaterial.integrated = 7` (`IntegratedAuth { allow_ui }`),
  `AUTH_METHOD_INTEGRATED = 7`, `supports_integrated_auth = 9` in both hello
  directions, highest-precedence `Trusted_Connection`/`Integrated Security`
  inference with its truthiness and disagreement rules, the dual capability
  gate, the completion-mode `allow_ui` policy, the mock outcome modes, and the
  three samples' accept-and-route contract. Host unit, ABI, SDK-conformance,
  and sample routing tests cover it (`docs/test-specs/phase-8/integrated-auth.md`).
- **Certificate implementation is deferred.** No `CertificateAuth`,
  `StoreCertificate`, `FileCertificate`, `CertificateStore`,
  `AUTH_METHOD_CERTIFICATE`, or `supports_certificate_auth` for the data-source
  identity is implemented. The host fails closed: any recognized
  `Certificate*` key is `IM001`, and an integrated selector together with a
  certificate key is `IM001` (the peer-selector rule). The certificate
  contract in decisions 3, 6, 7, and 10 remains the target for that follow-up.
- The Rust and C# samples are CSV-backed and the Java sample defaults to H2
  seeded from the same CSVs; none runs real SSPI. They accept and route
  `IntegratedAuth`. A real data-source backend owns the SSPI exchange.
  The mock scripts the exchange outcomes, so the default gate stays hermetic.
  The owner decision of 2026-12-24 keeps the samples accept-and-route only
  (won't-do / by design): the host contract is verified against the mock
  sidecar, and the samples' own tests cover accepting and recording the marker.
- ADR 0008 and the gRPC transport are unchanged; this ADR does not add
  certificate-store support to the host→sidecar transport.
