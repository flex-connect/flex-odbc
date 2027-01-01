# Launch-owned authentication material (Phase 7)

Launch mode stops depending on operator-provisioned files and the system trust
store. At each spawn the host mints a bearer token and an ephemeral self-signed
server certificate + key, delivers them over the child's inherited stdin pipe,
pins the minted leaf's SPKI SHA-256 for that child, and verifies the handshake
against the pin. Every endpoint (remote and loopback) now requires at least one
client credential, a certificate pair or a bearer token.

This spec supersedes:

- the material-provisioning parts of
  [`sidecar-launch-idle-stop.md`](sidecar-launch-idle-stop.md) and
  [`sidecar-launch-random-port.md`](sidecar-launch-random-port.md): the launch
  key no longer carries `TransportTokenFile` or `TransportTls*`, and launch mode
  needs no credential of its own;
- the `-Register -SidecarLaunchExecutable` material provisioning of
  [`build-sdk-register-launch-mode.md`](build-sdk-register-launch-mode.md);
- the sentence "The mock sidecar does not gain the flag" in
  [`launch-material-channel.md`](launch-material-channel.md). The mock now
  accepts `--launch-material-stdin` for the ABI tier. Every other rule of those
  specs (spawn, port, idle stop, relaunch, failure mapping, payload grammar)
  stays in force.

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS` change, and
no replay. The normative sources are:

- ADR 0021 decisions 1, 3, 4, 5, 6, 8, and 9
  (`docs/adr/0021-sidecar-launch.md`).
- ADR 0008 decisions 2, 3, 4, 5, 7, 10, and 12
  (`docs/adr/0008-grpc-auth.md`).
- `docs/test-specs/phase-7/launch-material-channel.md`, the frozen three-block
  stdin contract the host must produce.
- `docs/test-specs/phase-7/launch-executable-pin.md`, the optional
  `SidecarLaunchSha256` executable pin.

## Reference digest

### Task contract (verbatim)

> Task goal: launch mode owns its authentication material. At each spawn the
> host mints a random bearer token and an ephemeral self-signed server
> certificate (SAN 127.0.0.1) + PKCS#8 key with `rcgen` (which moves from
> dev-dependency to a production dependency of `flex-odbc`). It appends the
> bare `--launch-material-stdin` flag to the substituted `SidecarLaunchArgs`,
> writes the three-block payload to the child's inherited stdin pipe, closes
> it, and zeroizes its buffers. It pins the minted leaf's SPKI SHA-256 for that
> child and verifies it on the handshake in place of the system store (no
> fallback). A pin mismatch is a failed attempt: new port, fresh material,
> respawn, bounded by `SidecarLaunchTimeoutMs` and the attempt cap; exhaustion
> fails allocation as an establish-time `08001`. Launch mode reads ONLY
> `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`,
> `SidecarIdleTimeoutMs`; `TransportEndpoint`, `TransportTlsCert`,
> `TransportTlsKey`, `TransportTlsServerName`, `TransportTokenFile`, and
> `TransportIdleTimeoutMs` are not read (a present value is ignored, even if
> malformed). `ConfigError::RemoteMutualTlsRequired` is removed; every endpoint
> (remote and loopback) accepts a client certificate pair, a bearer token, or
> both, and requires at least one (`IM001` with neither). Fix the shared error
> name in the spec: rename `LoopbackCredentialRequired` to
> `CredentialRequired { endpoint: String }` (message "the endpoint {endpoint}
> requires a client certificate or a TransportTokenFile token").
> `scripts/build-sdk.ps1 -Register -SidecarLaunchExecutable` stops minting cert/key/token
> files, stops importing into the Root store, stops expanding
> `{cert}`/`{key}`/`{token}`, and writes only `ProtocolType`, `SidecarLaunchExecutable`,
> `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs` (no
> `TransportTokenFile`, no TLS value); `-NoTrustStore` no longer affects launch
> mode.

### ADR 0021 decision 9 (verbatim)

> ### 9. The host owns the launch material
>
> Launch mode no longer depends on operator-provisioned files or the system
> trust store. At each spawn the host mints:
>
> - a random bearer token, printable ASCII, from the host's entropy source;
> - an ephemeral self-signed server certificate with the SAN `127.0.0.1` and its
>   unencrypted private key, with `rcgen` (now a production dependency of
>   `flex-odbc`, using the `ring` backend the workspace already builds).
>
> It appends the bare flag `--launch-material-stdin` to the substituted
> `SidecarLaunchArgs`, writes exactly three length-prefixed blocks to the
> child's stdin — the certificate PEM (leaf first), the private-key PEM, and the
> token, each a 4-byte little-endian length followed by that many bytes — and
> then closes the write end. The framing is the sidecar contract frozen in
> `docs/test-specs/phase-7/launch-material-channel.md`; the payload is a few
> KiB, below the pipe buffer, so the write does not wait on the child reading.
> The child reads stdin to EOF before it binds.
>
> The material is held in redacted, zeroizing `Secret` buffers and is zeroized
> after the write. No secret is written to disk, placed on the command line, or
> put in the environment. The host keeps only the token it must present as
> `authorization: Bearer` metadata and the leaf's SPKI SHA-256 pin for that
> child, in the launcher's per-child state; the private key is dropped after the
> write.
>
> The host pins the minted leaf's SPKI SHA-256 for that child and verifies it on
> the handshake in place of the system store: the launch TLS plan uses a
> `rustls` `ServerCertVerifier` (through tonic's
> `Endpoint::tls_config_with_verifier`) that accepts only a presented leaf whose
> SPKI hash equals the pin and whose handshake signature verifies. It consults
> no root store and presents no client identity, and it never falls back to the
> system store. The pin is per child and per spawn; it is not a driver-key value
> and has no configuration surface.
>
> A pin mismatch is a failed attempt, like a lost port: the host draws a new
> port, mints fresh material, and respawns, bounded by `SidecarLaunchTimeoutMs`
> and the attempt cap. Exhausting the attempts fails the allocation as an
> establish-time transport failure (`08001`); it never degrades to a store-trust
> handshake. Minting, framing, or stdin-write failures are local defects
> (`IM001`). A relaunch after an idle stop, and a replacement launched by a new
> environment after a crash, mint fresh material; an established environment
> keeps the token and pin of the child it established against.

### ADR 0008 decision 12 (verbatim)

> ### 12. Launch-mode pinning is a production trust source
>
> A host-launched sidecar (ADR 0021) is authenticated by a per-child SPKI pin,
> not by the Windows system store. This is a production trust source, and it is
> the only one besides the store:
>
> - At each spawn the host mints an ephemeral self-signed server certificate and
>   key and a bearer token, delivers them to the child over its inherited stdin
>   pipe, and records the leaf's SPKI SHA-256 (ADR 0021 decision 9).
> - The client TLS plan for that child uses a `rustls` server-certificate
>   verifier that accepts the handshake only when the presented leaf's SPKI
>   SHA-256 equals the pin and the handshake signature verifies. It consults no
>   root store and presents no client identity, and it does not fall back to the
>   system store on a mismatch.
> - A pin mismatch is a failed launch attempt: the host draws a new port, mints
>   fresh material, and respawns within the launch deadline and attempt cap;
>   exhausting them is an establish-time failure (`08001`).
> - The pin is scoped to one child per spawn. It is held only in the launcher's
>   state, is never a driver-key value, and is not reachable from a DSN, a
>   connection string, or the environment. It is discarded when the child stops;
>   a relaunch mints fresh material and a fresh pin.
> - This is **not** the test-only trust seam of decision 11. The seam injects a
>   root into a test build; the launch pin is compiled into the release DLL and
>   trusts exactly the process the host started. The seam and the pin are
>   independent, and a launch plan uses the pin even when the seam is compiled
>   in.
> - Operator-started loopback and remote endpoints are unchanged: they trust the
>   Windows system store, and only that store.

### ADR 0021 decision 1 launch read set (verbatim)

> Launch mode reads only `ProtocolType`, `SidecarLaunchExecutable`,
> `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`:
> `TransportEndpoint`, `TransportTlsCert`, `TransportTlsKey`,
> `TransportTlsServerName`, `TransportTokenFile`, and `TransportIdleTimeoutMs`
> are not read, and a present value is ignored like `TransportEndpoint` today.

### ADR 0021 decision 4 failure mapping (verbatim rows that change or apply)

| Condition | Result |
|---|---|
| No launch values | Operator-started behavior, unchanged. |
| Launch values present but unusable (relative/missing executable, args without `{port}`, unparseable timeout) | Host-only environment; `IM001` on the connect entrypoints. |
| Minting the launch material fails (certificate generation, framing) or writing it to the child's stdin fails | Host-only environment; `IM001` on the connect entrypoints; no secret appears in the diagnostic. |
| The launched listener presents a certificate whose pinned key does not match the minted one | The host draws a new port, mints fresh material, and respawns within `SidecarLaunchTimeoutMs` and the attempt cap; the failed attempt is invisible. Exhausting the attempts fails the allocation as `08001`, never via the system store. |
| Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
| Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |

### ADR 0008 decision 2 credential rule (verbatim)

> - **Every endpoint requires at least one client credential.** A client
>   certificate pair, a bearer token, or both; neither is `IM001`. Remote and
>   loopback use the same rule, and a token is no longer a loopback-only
>   substitute for mutual TLS. The sidecar's policy remains the authority: a
>   server that requires mutual TLS or a token rejects an unauthenticated host,
>   which surfaces as `08001` at establish or `08S01` on a later call.

### Frozen stdin payload grammar (verbatim, `launch-material-channel.md`)

> The payload is exactly three blocks, in this order:
>
> 1. server certificate chain, PEM, leaf first;
> 2. unencrypted private key, PEM, one of PKCS#8 (`PRIVATE KEY`), PKCS#1
>    (`RSA PRIVATE KEY`), or SEC1 (`EC PRIVATE KEY`);
> 3. bearer token, raw bytes.
>
> Each block is a 4-byte little-endian unsigned length followed by exactly that
> many bytes:
>
> ```text
> +----------------+----------------+----------------+----------------+
> | len(cert) u32le| cert PEM bytes | len(key) u32le | key PEM bytes  | ...
> +----------------+----------------+----------------+----------------+
> ... | len(token) u32le | token bytes |
> ```
>
> - `MAX_BYTES = 1_048_576` bounds the whole payload.
> - Exactly three blocks: fewer is a truncated prefix or body, more is trailing
>   bytes.
> - No block may be empty.
> - No trailing bytes after the third block.

## Design decisions

1. **One mint per spawn.** `LaunchMaterial::mint()` produces a fresh 32-byte
   printable-ASCII token from `getrandom`, a self-signed leaf with the SAN
   `IP:127.0.0.1`, and its unencrypted PKCS#8 key from `rcgen` (the `ring`
   backend). `rcgen` becomes a production dependency of `flex-odbc`.
2. **The payload is framed, never a file.** `LaunchMaterial::frame()` returns
   the three length-prefixed blocks as a zeroizing `Secret<Vec<u8>>`. The
   launcher writes it to the child's piped stdin and drops the write end. No
   secret is written to disk, argv, or the environment.
3. **The launcher keeps only the token and the pin.** `EntryState` holds an
   `Arc<LaunchMaterial>` per live child so a concurrent acquire dials with the
   same token and pin; the private key is dropped with the material after the
   write (the token and pin live in the launcher state; the key does not).
4. **The pin replaces the store for a launch dial.** `GrpcClientPlan` gains
   `pin: Option<LaunchPin>`; a launch dial sets `pin = Some(..)`, carries no
   client identity (`cert_pem`/`key_pem` are `None`), and the gRPC client builds
   a `rustls` `ClientConfig` with a pinning `ServerCertVerifier` through
   `Endpoint::tls_config_with_verifier`. It loads no roots and never falls back
   to the system store.
5. **A pin mismatch is a failed attempt.** The pin verifier records a mismatch
   on the `LaunchPin` it was built from. A dial that fails with a recorded
   mismatch is a failed attempt: the launcher terminates the child, draws a new
   port, mints fresh material, and respawns, bounded by
   `MAX_LAUNCH_ATTEMPTS` and `SidecarLaunchTimeoutMs`. The failed attempt is
   invisible to the application; exhaustion returns `SidecarError::Launch`
   (the allocation fails with no handle, and a relaunch under a live
   environment reports the establish-time transport failure `08001`). A TLS
   failure with no recorded mismatch keeps today's rule: fatal, never a
   respawn, and never a system-store fallback.
6. **Launch mode reads only the launch set.** `read_registry` does not read the
   six transport values while `SidecarLaunchExecutable` is present (so even a non-string
   or malformed value cannot fail the load), and `resolve` neither parses
   `TransportIdleTimeoutMs` nor validates credentials in launch mode. The launch
   read set is `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`,
   `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs`, and `SidecarLaunchSha256`;
   the optional executable SHA-256 pin and its check are specified in
   [`launch-executable-pin.md`](launch-executable-pin.md). The resulting
   `DriverConfig.transport_idle_timeout` is `None` and `grpc_auth` is empty; the
   launch plan carries no operator material and no idle timeout.
7. **Every endpoint requires one credential.** `ConfigError::RemoteMutualTlsRequired`
   is removed and `ConfigError::LoopbackCredentialRequired` is renamed to
   `ConfigError::CredentialRequired { endpoint: String }`, message "the
   endpoint {endpoint} requires a client certificate or a TransportTokenFile
   token". Both loopback and remote use it, for a neither-credential key and
   for a half identity (which stays `IncompleteTlsIdentity`).
8. **Local defects are `IM001`; establish failures are `08001`.** Mint, frame,
   or stdin-write failure adds `ConfigError::LaunchMaterial { reason: String }`
   (message "could not prepare the launch material: {reason}") and returns
   `SidecarError::Config`, which the environment records as `IM001`. A failed
   pin handshake that survives the attempt cap is `SidecarError::Connect`, which
   the environment records as `08001`.
9. **No wire change.** No proto field, `PROTOCOL_VERSION`, capability bit,
   baseline, or ODBC behavior changes. No `test-data/expected/*` or
   `tools/sqlserver-baseline/` change.

## Host API contract

These names are fixed because the fixture calls them. A coder may add private
helpers, but these signatures and behaviors are the contract.

### `sdk/src/launcher.rs`

```rust
pub(crate) struct LaunchMaterial { /* zeroizing cert, key, token, spki pin */ }

impl LaunchMaterial {
    /// Mint a fresh token, self-signed leaf (SAN IP:127.0.0.1), and PKCS#8 key.
    pub(crate) fn mint() -> Result<Self, SidecarError>;
    pub(crate) fn token(&self) -> &Secret<String>;
    /// SHA-256 over the leaf's DER SubjectPublicKeyInfo.
    pub(crate) fn spki_sha256(&self) -> [u8; 32];
    pub(crate) fn pin(&self) -> LaunchPin;
    /// Three 4-byte little-endian length-prefixed blocks: cert, key, token.
    pub(crate) fn frame(&self) -> Secret<Vec<u8>>;
    #[cfg(test)]
    pub(crate) fn cert_pem(&self) -> &Secret<Vec<u8>>;
    #[cfg(test)]
    pub(crate) fn key_pem(&self) -> &Secret<Vec<u8>>;
}
```

- `mint()` appends the bare flag `--launch-material-stdin` to the substituted
  `SidecarLaunchArgs` at spawn time (not in `mint`), so the flag appears exactly
  once even when the template already ends in whitespace.
- `EntryState` gains `material: Option<Arc<LaunchMaterial>>`.
  `Entry::ensure_running(&self, exclude: &[u16])` returns
  `Result<(Ensured, u16, Arc<LaunchMaterial>), SidecarError>`: a new spawn mints
  and stores fresh material; `Ensured::AlreadyRunning` returns the live child's
  stored material.
- `Entry::dial` uses the material's token and pin for the dial plan and returns
  a `DialFailure::PinMismatch` when the plan's pin recorded a mismatch;
  `acquire` treats it like an early exit (terminate, new port, fresh material,
  attempt count) and exhaustion returns `SidecarError::Launch`.
- `acquire` builds the dial plan as
  `plan.for_launch_dial(port, material.token().clone(), material.pin())`.
- `platform::spawn_child(program, args)` returns the child and its stdin write
  end (`Result<(Child, std::process::ChildStdin), PlatformError>`); the launcher
  writes `material.frame()`, drops the write end, then dials. The launcher
  updates `spawn_child_inherits_the_standard_handles` (stdin is now a pipe) and
  adds a platform test that the write end accepts the framed payload and closes.

  Note (2026-12-20, `launch-failure-diagnostics`): the `spawn_child` return
  type here and the stdin-only update of
  `spawn_child_inherits_the_standard_handles` are superseded by
  `SpawnedChild { child, stdin, stderr }` and the stderr pipe in
  `launch-failure-diagnostics.md` (ADR 0032). The material framing, minting,
  pinning, and stdin-only rules stay in force.

### `sdk/src/transport.rs`

```rust
/// A per-child server-certificate pin: SHA-256 of the leaf SPKI, plus the
/// verifier's mismatch record. `Clone` shares the record.
#[derive(Clone, Debug)]
pub(crate) struct LaunchPin { /* [u8; 32] + Arc<AtomicBool> mismatch */ }

impl LaunchPin {
    pub(crate) fn new(spki_sha256: [u8; 32]) -> Self;
    pub(crate) fn spki_sha256(&self) -> [u8; 32];
    /// Whether the presented leaf's SPKI SHA-256 equals the pin. A different
    /// leaf records a mismatch.
    pub(crate) fn accepts_leaf(&self, leaf: &rustls_pki_types::CertificateDer<'_>) -> bool;
    /// Whether any presented leaf has failed the pin since the mint.
    pub(crate) fn recorded_mismatch(&self) -> bool;
}

impl PartialEq for LaunchPin { /* the SPKI hash only */ }
impl Eq for LaunchPin {}

pub struct GrpcClientPlan {
    // existing fields ...
    /// The launch child's server-certificate pin; `None` outside a launch dial.
    pub(crate) pin: Option<LaunchPin>,
}

impl GrpcClientPlan {
    pub(crate) fn for_launch_dial(
        &self,
        port: u16,
        token: Secret<String>,
        pin: LaunchPin,
    ) -> GrpcClientPlan;
}
```

- `build_grpc_client_plan`'s launch branch returns `token: None`,
  `pin: None`, `cert_pem: None`, `key_pem: None`, `idle_timeout: None`,
  `server_name: "127.0.0.1"`, and does not call `read_client_material`,
  `validate_loopback_credentials`, or `validate_server_name`.
- `LaunchPin::accepts_leaf` is the verifier's whole decision (hash compare), so
  it is unit-testable without a socket; the `ServerCertVerifier` wrapper in
  `sdk/src/ipc/grpc.rs` calls it and adds the signature check.
- Non-launch plans set `pin: None` and are otherwise unchanged.

### `sdk/src/config.rs`

- `ConfigError::CredentialRequired { endpoint: String }` replaces
  `LoopbackCredentialRequired`; `RemoteMutualTlsRequired` is removed.
- `ConfigError::LaunchMaterial { reason: String }` is `IM001`.
- Test-only `DriverConfig::test_launch(executable: PathBuf, auth: GrpcAuthKeys)`
  builds a launch configuration with `transport_endpoint: None`,
  `transport_idle_timeout: Some(7 s)`, and the given (deliberately unread)
  auth values.
- `SidecarLaunchSha256` (property `sidecar.launch_sha256`) is an optional
  executable-file SHA-256 pin; see
  [`launch-executable-pin.md`](launch-executable-pin.md) for the constants,
  `DriverConfig.sidecar_launch_sha256`, `ConfigError::InvalidLaunchSha256`, and
  `recheck_launch_path(path, sha256)`.

### `sdk/Cargo.toml`

- `rcgen = "0.14"` moves from `[dev-dependencies]` to `[dependencies]`.
- `flex-odbc-server = { path = "../crates/flex-odbc-server" }` is added under
  `[dev-dependencies]` so the framing test parses with the frozen server
  parser. (Test-only; it does not enter the shipped DLL.)

## Mock sidecar contract (`test-harness/src/bin/mock_sidecar.rs`, coder)

- `--launch-material-stdin` is a bare flag. Combined with `--tls-cert`,
  `--tls-key`, `--token-file`, or `--client-ca` it is a usage error (exit 2,
  message contains `--launch-material-stdin` and `cannot be combined`).
- With the flag, the mock parses options, then reads stdin to EOF and parses it
  with `flex_odbc_server::LaunchMaterial::read` **before** the
  `MOCK_SIDECAR_MODE` handling and before binding. A parse error prints
  `launch material` on stderr, opens no listener, and exits 2. `--tls-cert` and
  `--tls-key` are not required and no material file is opened.
- `MOCK_SIDECAR_IGNORE_LAUNCH_MATERIAL=1` (with the flag): after reading and
  parsing the host payload, discard its certificate and key, mint a fresh
  self-signed certificate with `rcgen` (SAN `IP:127.0.0.1`), and serve that
  instead. The token stays the host's (no call is dispatched, because the host
  rejects the certificate first). This is the impostor listener.
- Without the flag, behavior is exactly today's.

## Script contract (`scripts/build-sdk.ps1`, coder)

`-Register -SidecarLaunchExecutable` writes only `ProtocolType`, `SidecarLaunchExecutable`,
`SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`; it
writes no `TransportEndpoint`, no `TransportTokenFile`, and no `TransportTls*`
value, mints no certificate/key/token file, imports nothing into
`Cert:\CurrentUser\Root`, and performs no `{cert}`/`{key}`/`{token}` expansion.
`SidecarLaunchSha256` is an optional driver-key value set directly; the script
does not write it.
`-NoTrustStore` has no effect in launch mode. The executable and `{port}`
validation is unchanged, and the launch-mode conflicts (`-TransportEndpoint`,
`-Port`, `-TokenFile`) stay errors. Required self-tests (names are fixed):

- `launch-value-map`: the launch map has no `TransportTokenFile` and no
  `TransportTls*` value, and no `TransportEndpoint`; the removals still drop a
  stale `TransportEndpoint`; the non-launch map is unchanged.
- `launch-arg-substitution`: removed; replace it with
  `launch-args-are-verbatim`, which asserts the template survives unchanged
  (including a literal `{cert}`/`{key}`/`{token}`) and still contains `{port}`.
- `launch-inputs` and `launch-mode-conflicts`: unchanged.
- `material-mint` stays for local mode only.

## Test list

The optional `SidecarLaunchSha256` executable pin and its tests are specified
in [`launch-executable-pin.md`](launch-executable-pin.md).

### Tier 1: `sdk/src/config.rs` unit tests (`mod launch`)

- `launch_ignores_every_transport_material_and_idle_key` - a launch key with a
  malformed `TransportEndpoint`, an unreadable `TransportTlsCert`/`Key`, an
  invalid `TransportTlsServerName`, an unreadable `TransportTokenFile`, and a
  non-numeric `TransportIdleTimeoutMs` loads and plans; `transport_idle_timeout`
  is `None`, `grpc_auth` is empty, the plan has no cert/key/token/idle timeout.
- `launch_ignores_a_non_string_transport_idle_timeout` - a `REG_DWORD`
  `TransportIdleTimeoutMs` is not read (no `RegistryType`).
- `launch_requires_no_client_credential` - a launch key with no credential
  loads and plans; the base plan has no token (minted per spawn).
- `launch_ignores_a_half_identity` - a lone `TransportTlsCert` or
  `TransportTlsKey` is ignored in launch mode.
- `launch_ignores_a_configured_server_name` - `TransportTlsServerName` does not
  change the launch plan's server name.
- `launch_dial_plan_carries_the_minted_token_and_pin` - `for_launch_dial`
  carries the token, pin, port, and launch key, with no client identity.
- Existing launch validation tests stay unchanged (relative/missing
  executable, args without `{port}`, unparseable launch/idle timeout).
- `launch_absent_still_requires_an_endpoint`, `retired_names_do_not_enable_launch`,
  and the non-launch registry tests stay unchanged.

### Tier 2: `sdk/src/transport.rs` unit tests (`mod material`)

- `loopback_requires_a_credential` (updated) - `CredentialRequired`, `IM001`,
  message "the endpoint ... requires a client certificate or a
  TransportTokenFile token".
- `remote_accepts_a_token_only` - a remote key with only a token file plans.
- `remote_accepts_a_certificate_only` - a remote key with only a cert pair
  plans.
- `remote_requires_at_least_one_credential` (replaces
  `remote_requires_mutual_tls_and_accepts_the_file_token`) - a remote key with
  neither is `CredentialRequired`, `IM001`.
- `launch_plan_has_no_client_identity_or_transport_idle_timeout` - a launch
  configuration whose auth names unreadable cert/key/token files plans; the
  plan has no cert/key/token, no idle timeout, no pin, and a launch plan.
- `launch_dial_plan_carries_the_token_and_pin` - the dial clone carries the
  token, pin, port, server name, and launch key; no client identity.
- `operator_plan_has_no_launch_pin` - a non-launch plan has `pin: None`.

### Tier 3: `sdk/src/launcher.rs` unit tests (`mod owned_material`)

- `mint_produces_a_self_signed_loopback_leaf` - the leaf verifies as its own
  root for `ServerName::IpAddress(127.0.0.1)` (SAN), and the key matches the
  leaf (SPKI comparison with `rustls::server::ParsedCertificate` +
  `ring::sign::any_supported_type`).
- `frame_is_three_length_prefixed_blocks_in_order` - three 4-byte little-endian
  lengths, no empty block, cert/key/token in order, and
  `flex_odbc_server::LaunchMaterial::parse` accepts the bytes and reports the
  same token.
- `spki_pin_is_32_bytes_and_differs_between_mints` - two mints give 32-byte
  pins and different tokens.
- `relaunch_mints_fresh_material` - `ensure_running`, `fail_launch`,
  `ensure_running` again: the second material has a different token and a
  different pin.
- `pin_accepts_the_matching_leaf_and_rejects_another` - `LaunchPin` from mint A
  accepts A's leaf and rejects B's leaf.
- `pin_records_a_mismatch` - a matching leaf leaves `recorded_mismatch()` false;
  a different leaf sets it true, on the same clone the verifier would hold.
- `relaunch_chooses_a_new_port` (updated to the three-tuple `ensure_running`).

### Tier 4: `sdk/abi-tests/tests/launch.rs`

- `launch_success_allocates_and_connects` (adapted fixture).
- `launch_success_leaves_no_material_file` (new) - after a successful connect,
  the fixture directory holds only `bound-ports.txt` (no `server.pem`,
  `server-key.pem`, `token`, or any `.pem`), and a `LOCALAPPDATA` pointed at a
  fresh directory stays empty (the host creates no state directory).
- `launch_impostor_listener_is_rejected_without_fallback` (new) - with
  `MOCK_SIDECAR_IGNORE_LAUNCH_MATERIAL=1`, allocation returns `SQL_ERROR` with
  a null environment, the mock reported at least two bound ports (it
  respawned), every reported port is closed afterwards, and no environment
  handle was returned (no fallback succeeded).
- `launch_ignores_operator_transport_configuration` (replaces
  `launch_ignores_a_configured_endpoint` and
  `launch_default_verification_name_is_the_dial_host`) - a launch key with a
  malformed `TransportEndpoint`, a bad `TransportTlsServerName`, an unreadable
  `TransportTlsCert`/`Key`, an unreadable `TransportTokenFile`, and a
  non-numeric `TransportIdleTimeoutMs` connects and launches.
- `launch_connected_but_idle_holds_the_process` (renamed from
  `launch_connected_but_idle_holds_channel_and_process`) - no
  `TransportIdleTimeoutMs` is set (it is unread); the process and an execution
  survive the idle grace, and the idle stop fires after the last disconnect.
- `launch_readiness_timeout_fails_allocation` and
  `launch_early_exit_fails_allocation_promptly` - adapted to the material-free
  arguments (`launch_args_for(bind, port_file)`); the early exit uses
  `MOCK_SIDECAR_MODE=close`.
- Every other existing launch test is adapted only to the new fixture (no
  material files).

### Coder-owned coverage (not in this fixture)

- `sdk/src/platform.rs`: `spawn_child_inherits_the_standard_handles` updated
  for the stdin pipe, plus a write-end test.
- `sdk/src/ipc/grpc.rs`: a launch plan builds a pinned client config and a
  mismatched pin fails the handshake (mock impostor covers the end-to-end path).
- `scripts/build-sdk.ps1` self-tests as listed above.

## Expected outcomes

| Case | Input | Result |
|---|---|---|
| Launch key with transport material/idle values | malformed/unreadable values | load and plan succeed; values ignored |
| Launch key with no credential | `SidecarLaunchExecutable` + args only | load and plan succeed |
| Launch with a half client identity | lone cert or key | ignored; plan succeeds |
| Launch with a server-name override | `TransportTlsServerName` | plan server name stays `127.0.0.1` |
| Launch dial plan | port, token, pin | carries all three; no client identity |
| Remote token only | token file | plan succeeds |
| Remote certificate only | cert + key | plan succeeds |
| Remote or loopback with neither | no credential | `IM001`, `CredentialRequired` |
| Mint | `mint()` | self-signed leaf, SAN IP:127.0.0.1, matching PKCS#8 key |
| Frame | `frame()` | three non-empty 4-byte-LE blocks; server parser accepts |
| Two mints | `mint()` twice | different tokens, different 32-byte pins |
| Pin match / mismatch | `LaunchPin::accepts_leaf` | true for the minted leaf; false for another, which records the mismatch |
| Relaunch | `ensure_running`, `fail_launch`, `ensure_running` | fresh token and pin, new port |
| Launch success (ABI) | mock with the flag | connect succeeds; no material file, no state directory |
| Impostor listener (ABI) | `MOCK_SIDECAR_IGNORE_LAUNCH_MATERIAL=1` | `SQL_ERROR`, null env, >= 2 spawns, ports closed |
| Launch with operator transport config (ABI) | junk values | connect succeeds |
| Early exit (ABI) | `MOCK_SIDECAR_MODE=close` | `SQL_ERROR`, null env, promptly, no bound port |
| Readiness timeout (ABI) | child on a fixed port | `SQL_ERROR`, null env, after the deadline |

## Replay plan

- Not an ODBC entrypoint: no `ScenarioDefinition`, no
  `tools/sqlserver-baseline/` scenario, no `REQUIRED_SCENARIOS` entry, no
  `test-data/expected/*` change, and no SQL capture. Every case above is a Rust
  unit or ABI test, so `replay` and `portability` do not apply (nothing is
  replayed by the harness, and no baseline is read).
- No `PENDING_REPLAY` entry is added or removed.
- `DriverApi` methods: none.
- The fixture commit is expected red. Red reasons: the new host API names do
  not exist yet (`LaunchMaterial`, `LaunchPin`, `GrpcClientPlan::pin`,
  `for_launch_dial(port, token, pin)`, `ConfigError::CredentialRequired`,
  `DriverConfig::test_launch`), and the ABI launch tier fails at runtime
  because the built DLL still requires a loopback credential and file material.
- Green criteria: `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`
  pass against a DLL built with `--features test-trust-roots`, plus the mock.

## Conflicts / pending

- **The mock gains the flag.** `launch-material-channel.md` says the mock does
  not; this spec supersedes that sentence for the ABI tier. The frozen payload
  grammar and the sample/SDK flag behavior are unchanged.
- **`TransportTlsServerName` is unread in launch mode.** It supersedes ADR 0021
  decision 8's sentence that it still names the verification target; decision
  9's pin verifier does not check a name, and decision 1's read set excludes
  it. No ODBC reference is involved, so no `docs/archive/deferred.md` entry.
- **`TransportIdleTimeoutMs` no longer closes a launched environment's
  channel.** The process idle stop bounds the child instead (ADR 0021 decision
  1); the ABI test is renamed accordingly.
- **Test-only fixture change.** `crates/flex-odbc-test-support/src/driver_config.rs`
  and `sdk/Cargo.toml` (dev-dependency only) are fixture files owned by this
  role; the production `rcgen` move is the coder's.
