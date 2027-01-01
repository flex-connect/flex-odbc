# Launch executable SHA-256 pin (Phase 7)

## Reference

This is not an ODBC entrypoint, so there is no Microsoft ODBC reference page,
no SQL Server scenario, no baseline capture, no `REQUIRED_SCENARIOS` change, and
no replay. The normative sources are:

- `docs/adr/0021-sidecar-launch.md` decisions 1, 3, 4, 5, and 9.
- `docs/adr/0008-grpc-auth.md` decision 12.
- `docs/test-specs/phase-7/launch-owned-material.md`.
- `docs/archive/deferred/archive/2026-12.md#def-2026-12-17-launch-executable-signature-pin`.

## Reference digest

Verbatim from the sources above. Do not paraphrase.

### ADR 0021 decision 1 (launch read set and validation)

> `TransportEndpoint` is required only when launch mode is off. In launch mode
> the host derives the endpoint: it chooses a free loopback port and dials
> `https://127.0.0.1:<port>`, so a configured `TransportEndpoint` is not read
> (decision 8). Launch mode reads only `ProtocolType`, `SidecarLaunchExecutable`,
> `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and `SidecarIdleTimeoutMs`:
> `TransportEndpoint`, `TransportTlsCert`, `TransportTlsKey`,
> `TransportTlsServerName`, `TransportTokenFile`, and `TransportIdleTimeoutMs`
> are not read, and a present value is ignored like `TransportEndpoint` today.
> The host mints the bearer token and the server certificate itself and delivers
> them over the child's stdin (decision 9), so there is no material file to name
> and no loopback credential rule to satisfy. A key with
> no launch values behaves exactly as today (operator-started or remote). A key
> with `SidecarLaunchExecutable` present must satisfy all of the following or it is
> present-but-unusable (`IM001` on the connect entrypoints, host-only
> environment):
>
> - `SidecarLaunchExecutable` is absolute, exists, and is a file;
> - `SidecarLaunchArgs`, if present, does not set `--bind`/`-bind` and does not
>   contain `{port}`;
> - `SidecarLaunchTimeoutMs` parses if present;
> - `SidecarIdleTimeoutMs` parses if present.

### ADR 0021 decision 3 (spawn before dialing)

> At the first `SQLAllocHandle(SQL_HANDLE_ENV)` that needs the launched server:
>
> 1. Validate the launch values (decision 1) before spawning.
> 2. Choose a free loopback port (decision 8), append `--bind 127.0.0.1:<port>`
>    to `SidecarLaunchArgs`, and create the child with the executable quoted as
>    the first command-line token, the configured args plus the host's bind and
>    material flags appended verbatim, the host environment inherited, and the
>    child's current directory set to the executable's directory. The host
>    creates one stdin pipe for the launch
>    material (decision 9) and closes its write end after the framed payload;
>    stdout and stderr stay inherited, so sidecar logs remain visible and a full
>    output pipe buffer cannot deadlock it. The child is created with
>    `CREATE_NO_WINDOW` (`0x08000000`), so a GUI host (for example `odbcad32.exe`
>    or ODBC Test) launching a console sidecar such as `java.exe` creates no
>    console window; inherited stdout and stderr handles still work when the
>    parent has them.

Note (2026-12-20, `launch-failure-diagnostics`): the "stdout and stderr stay
inherited" and "inherited stdout and stderr handles" sentences above are
superseded by ADR 0032 (`docs/test-specs/phase-7/launch-failure-diagnostics.md`):
stdout stays inherited; stderr is a drained, redacted, mirrored pipe. The rest
of the quote and decision 4 stay in force.

### ADR 0021 decision 4 (failure mapping)

> | Condition | Result |
> |---|---|
> | No launch values | Operator-started behavior, unchanged. |
> | Launch values present but unusable (relative/missing executable, args setting `--bind`/`-bind` or containing `{port}`, unparseable timeout) | Host-only environment; `IM001` on the connect entrypoints. |
> | Minting the launch material fails (certificate generation, framing) or writing it to the child's stdin fails | Host-only environment; `IM001` on the connect entrypoints; no secret appears in the diagnostic. |
> | The launched listener presents a certificate whose pinned key does not match the minted one | The host draws a new port, mints fresh material, and respawns within `SidecarLaunchTimeoutMs` and the attempt cap; the failed attempt is invisible. Exhausting the attempts fails the allocation as `08001`, never via the system store. |
> | The chosen port is taken before the child binds | The host chooses another port and retries within the readiness deadline; the failed attempt is invisible to the application. |
> | Spawn fails (access denied, not executable) | Host-only environment; `IM001` on the connect entrypoints, with the OS error on stderr. |
> | Child exits before readiness, or the readiness deadline expires | Environment allocation fails, like today's channel or handshake failure; details on stderr because no handle exists. |
> | Child exits after the session is established | `08S01`, transport down, as today. |
> | Child exits during `free_env` teardown | Ignored. |
> | Idle stop with no connected connection | Not a failure. The next sidecar-backed call relaunches and reopens; a failed relaunch uses the rows above. |
> | Idle stop while a connection is connected | Cannot occur: the timer requires zero connected connections. |
>
> No new SQLSTATE is introduced. A launch failure is never reported as a data
> error on a statement.

### ADR 0021 decision 5 (security boundaries)

> - The host executes the path itself with `CreateProcess`-style argument
>   passing; there is no shell, no `cmd /c`, and no environment expansion from
>   the driver key. Relative paths are rejected, and the working directory is
>   the executable's directory.
>
> - The launch executable is re-checked at every spawn, not only at
>   configuration discovery. It must be a regular file the host can open with
>   `FILE_SHARE_READ`, and its DACL may grant write only to the current user,
>   the owner when an ACE uses the `OWNER RIGHTS` SID and the owner is the
>   current user, Administrators, or Local System. Write means the
>   write-specific file rights after `MapGenericMask`; read and execute rights,
>   including `READ_CONTROL` and `SYNCHRONIZE`, are accepted, deny ACEs are
>   ignored, and inherited ACEs count. Every access-allowed ACE type, including
>   object and callback ACEs, is checked, and the walk fails closed (refused as
>   unverifiable) on a NULL DACL, an oversized ACL, a `GetAce` failure before
>   the ACE count, or an access-allowed ACE type whose mask cannot be
>   interpreted. A target writable by another principal is `IM001` before any
>   process is created. An Authenticode signature or a hash pin is not part of
>   v1; the per-child SPKI pin and token are the authentication.

### ADR 0021 decision 9 (host-owned launch material)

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

### ADR 0008 decision 12 (launch-mode pinning is a production trust source)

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

### `launch-owned-material.md` task contract (launch read set)

> Launch mode reads ONLY
> `ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`,
> `SidecarIdleTimeoutMs`; `TransportEndpoint`, `TransportTlsCert`,
> `TransportTlsKey`, `TransportTlsServerName`, `TransportTokenFile`, and
> `TransportIdleTimeoutMs` are not read (a present value is ignored, even if
> malformed).

### `launch-owned-material.md` design decision 6 (launch read set)

> 6. **Launch mode reads only the launch set.** `read_registry` does not read the
>    six transport values while `SidecarLaunchExecutable` is present (so even a non-string
>    or malformed value cannot fail the load), and `resolve` neither parses
>    `TransportIdleTimeoutMs` nor validates credentials in launch mode. The
>    resulting `DriverConfig.transport_idle_timeout` is `None` and `grpc_auth` is
>    empty; the launch plan carries no operator material and no idle timeout.

### Deferred entry (verbatim)

> ### DEF-2026-12-17-launch-executable-signature-pin — Launch executable signature pin — deferred
> - Function: cross-cutting
> - Found by: security intake G6-20; task `10-secrets-auth`.
> - Observed: the spawn path now checks the launch path's owner and DACL, but it
>   does not verify an Authenticode signature or a `SidecarLaunchSha256` value.
> - Needed: a separate change adds a signature or hash pin; the per-child SPKI
>   pin and token are the current authentication (ADR 0021 §5, decision 9).

## Design decisions

1. **Mechanism: optional SHA-256 pin of the launch executable file.** The
   driver-key value is `SidecarLaunchSha256` (property
   `sidecar.launch_sha256`). Authenticode is NOT added in this change; the
   task's "and/or" allows the hash pin, and no new driver-key value for a
   signature is invented.
2. **Value grammar.** Optional; absent, empty, or whitespace-only means no pin
   (default behavior unchanged). Otherwise trim ASCII whitespace and require
   exactly 64 ASCII hex digits (case-insensitive). A malformed value is
   `ConfigError::InvalidLaunchSha256 { value }` with Display
   `invalid SidecarLaunchSha256 '{value}': expected 64 hexadecimal characters`,
   SQLSTATE `IM001`.
3. **Read set.** `SidecarLaunchSha256` joins the launch read set
   (`ProtocolType`, `SidecarLaunchExecutable`, `SidecarLaunchArgs`,
   `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs`, `SidecarLaunchSha256`).
   Outside launch mode it is inert (a malformed string is ignored; it does not
   enable launch and does not count as a connection value, so a key with only
   `SidecarLaunchSha256` is `NotFound`/`IM002`). In launch mode a non-string
   value is `RegistryType` (`IM001`), consistent with `SidecarLaunchArgs`.
4. **Config load.** Keep the existing path checks first (absolute, exists,
   file, DACL), then parse the pin and, when present, compute the file's
   SHA-256 and compare. Mismatch is
   `ConfigError::InvalidLaunchPath { value: path, reason: "the file's SHA-256 does not match SidecarLaunchSha256" }`
   (`IM001`). An unreadable file for hashing is
   `ConfigError::InvalidLaunchPath { value: path, reason: "the file could not be read for the SHA-256 check" }`
   (`IM001`).
5. **Spawn path.** `recheck_launch_path(path, sha256)` re-runs the DACL check
   and, when a pin is present, re-computes the SHA-256 and compares;
   mismatch/unreadable uses the same `InvalidLaunchPath` reasons (`IM001`)
   before any process is created. `DriverConfig` carries
   `sidecar_launch_sha256: Option<[u8; 32]>`; `LaunchPlan` and `LaunchSpec`
   carry `sha256: Option<[u8; 32]>`; `build_grpc_client_plan` copies it and
   `for_launch_dial` preserves it.
6. **Distinct from the per-child SPKI pin.** The new pin is an executable-file
   pin, not the per-child server-certificate SPKI pin. The per-child SPKI pin
   remains not a driver-key value and has no configuration surface (ADR 0021
   decision 9, ADR 0008 decision 12). The executable pin is optional and
   default-off; absent means no pin and default behavior unchanged.
7. **No wire change.** No proto field, `PROTOCOL_VERSION`, capability bit,
   baseline, or ODBC behavior changes. No `test-data/expected/*` or
   `tools/sqlserver-baseline/` change.
8. **No Authenticode.** Authenticode is not added in this change; the task's
   "and/or" allows the hash pin, and no new driver-key value for a signature is
   invented.

## Host API contract

These names are fixed because the fixture calls them. A coder may add private
helpers, but these signatures and behaviors are the contract.

### `sdk/src/config.rs`

```rust
pub const REGISTRY_SIDECAR_LAUNCH_SHA256: &str = "SidecarLaunchSha256";
pub const PROPERTY_SIDECAR_LAUNCH_SHA256: &str = "sidecar.launch_sha256";

pub struct DriverConfig {
    // existing fields ...
    pub sidecar_launch_sha256: Option<[u8; 32]>,
}

pub(crate) fn recheck_launch_path(
    path: &Path,
    sha256: Option<[u8; 32]>,
) -> Result<(), ConfigError>;
```

- `ConfigError::InvalidLaunchSha256 { value: String }` is added to the enum in
  `sdk/src/error.rs`; its Display is
  `invalid SidecarLaunchSha256 '{value}': expected 64 hexadecimal characters`
  and `sql_state()` returns `IM001`.
- `recheck_launch_path` re-runs the DACL check and, when `sha256` is `Some`,
  re-computes the file's SHA-256 and compares. Mismatch and unreadable use the
  two fixed `InvalidLaunchPath` reasons above.
- `validate_launch_path` keeps the existing path checks first (absolute,
  exists, file, DACL), then parses the pin and, when present, hashes and
  compares.

### `sdk/src/platform.rs`

```rust
pub(crate) fn file_sha256(path: &Path) -> std::io::Result<[u8; 32]>;
```

- Streaming SHA-256 over the file bytes.

### `sdk/src/platform/security.rs`

```rust
pub(crate) fn check_launch_path_sha256(
    path: &Path,
    expected: [u8; 32],
) -> Result<(), &'static str>;
```

- Returns `Ok(())` when the file's SHA-256 equals `expected`.
- Returns `Err("the file's SHA-256 does not match SidecarLaunchSha256")` on a
  mismatch.
- Returns `Err("the file could not be read for the SHA-256 check")` when the
  file is missing or unreadable.

### `sdk/src/transport.rs`

```rust
pub(crate) struct LaunchPlan {
    // existing fields ...
    pub sha256: Option<[u8; 32]>,
}
```

- `build_grpc_client_plan` copies `config.sidecar_launch_sha256` into the
  launch plan; `for_launch_dial` preserves it.

### `sdk/src/launcher.rs`

```rust
struct LaunchSpec {
    // existing fields ...
    sha256: Option<[u8; 32]>,
}
```

- `LaunchSpec::from_plan` copies `plan.sha256`.
- `spawn` calls `recheck_launch_path(&spec.executable, spec.sha256)` before
  minting material or creating a process.

## Test list

### Tier 1: `sdk/src/config.rs` unit tests (`mod launch`)

- `launch_sha256_constants_match_the_driver_key_names` - the registry and
  property constants have the exact fixed names.
- `launch_sha256_absent_or_empty_is_no_pin` - absent, empty, and
  whitespace-only values load with `sidecar_launch_sha256: None` and a launch
  plan with `sha256: None`.
- `launch_sha256_accepts_upper_and_lower_hex` - lower-case, upper-case, and
  ASCII-whitespace-padded 64-hex values load and store the same `[u8; 32]`.
- `launch_sha256_matching_digest_loads_and_stores_the_pin` - a matching digest
  loads and stores the pin.
- `launch_sha256_malformed_is_im001` - short, long, non-hex, internal-space,
  and `0x`-prefixed values are `InvalidLaunchSha256`/`IM001`; Display is
  `invalid SidecarLaunchSha256 'abc': expected 64 hexadecimal characters`.
- `launch_sha256_mismatch_is_invalid_launch_path_im001` - a valid 64-hex
  digest that is not the file's is `InvalidLaunchPath` with reason
  `the file's SHA-256 does not match SidecarLaunchSha256` and `IM001`.
- `launch_sha256_path_checks_precede_pin_parse` - a missing executable with a
  malformed pin is `InvalidLaunchPath` (`the file does not exist`), not
  `InvalidLaunchSha256`.
- `launch_sha256_without_launch_is_inert` - a malformed or valid pin on a
  non-launch key loads with `sidecar_launch_sha256: None`.
- `launch_sha256_pin_only_key_is_not_found_im002` - a key with only
  `SidecarLaunchSha256` (malformed or valid) is `NotFound`/`IM002`.
- `launch_sha256_non_string_in_launch_mode_is_registry_type_im001` - a
  `REG_DWORD` pin in launch mode is `RegistryType`/`IM001`.
- `launch_plan_carries_the_pin_and_for_launch_dial_preserves_it` - the launch
  plan carries `sha256` and `for_launch_dial` preserves it.

### Tier 2: `sdk/src/platform.rs` unit tests (`mod tests`)

- `file_sha256_matches_a_known_digest` - `b"abc"` hashes to
  `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad`.
- `file_sha256_streams_a_large_file` - a 200,000-byte file matches
  `Sha256::digest`.
- `file_sha256_reports_a_missing_file` - a missing path returns `Err`.

### Tier 3: `sdk/src/platform/security.rs` unit tests (`mod tests`)

- `check_launch_path_sha256_accepts_the_matching_file` - a matching file is
  `Ok(())`.
- `check_launch_path_sha256_rejects_another_digest` - a different digest is
  `Err("the file's SHA-256 does not match SidecarLaunchSha256")`.
- `check_launch_path_sha256_reports_a_missing_or_unreadable_file` - a missing
  file and a file held without sharing are
  `Err("the file could not be read for the SHA-256 check")`.

### Tier 4: `sdk/src/launcher.rs` unit tests (`mod tests`)

- `spawn_rechecks_the_sha256_pin_at_spawn` - a launchable `cmd.exe` copy is
  hashed, modified, and `spawn(&spec, 0)` fails with `InvalidLaunchPath` and
  reason `the file's SHA-256 does not match SidecarLaunchSha256`; a marker the
  child would create does not exist (no child).
- `spawn_with_a_matching_sha256_pin_spawns` - a matching pin spawns a live
  child, which the test terminates and reaps.
- `launch_spec_from_plan_carries_the_sha256_pin` - `LaunchSpec::from_plan`
  copies `Some` and `None`.
- Existing `launch_rechecks_the_path_dacl_at_spawn` is updated to
  `recheck_launch_path(&path, None)` and `sha256: None`.

### Tier 5: `sdk/abi-tests/tests/launch.rs`

- `launch_sha256_pin_matches_the_mock_and_connects` - a launch fixture with
  `SidecarLaunchSha256` set to the mock's SHA-256 connects.
- `launch_sha256_mismatch_is_host_only_im001_without_a_child` - a wrong 64-hex
  digest is host-only `IM001` on `SQLConnect` and `SQLDriverConnect`, with no
  child launched.
- `launch_sha256_malformed_is_host_only_im001_without_a_child` - malformed
  values (short, long, non-hex, non-64) are host-only `IM001`, with no child
  launched.

## Expected outcomes

| Case | Input | Result |
|---|---|---|
| Pin absent/empty/whitespace | no value, `""`, `"   "`, `"\t\n"` | no pin; load succeeds; plan `sha256: None` |
| Pin matching lower/upper hex | 64 hex digits, case-insensitive, ASCII-trimmed | load succeeds; stores `[u8; 32]`; plan carries pin; dial preserves pin |
| Pin malformed | short, long, non-hex, internal space, `0x` prefix | `InvalidLaunchSha256`, `IM001`, Display `invalid SidecarLaunchSha256 '{value}': expected 64 hexadecimal characters` |
| Pin mismatch | valid 64-hex digest not equal to the file's | `InvalidLaunchPath`, reason `the file's SHA-256 does not match SidecarLaunchSha256`, `IM001` |
| Pin unreadable file for hashing | missing or unreadable file | `InvalidLaunchPath`, reason `the file could not be read for the SHA-256 check`, `IM001` |
| Path check precedes pin parse | missing executable + malformed pin | `InvalidLaunchPath` (`the file does not exist`), `IM001` |
| Pin without launch | malformed or valid pin on a non-launch key | inert; `sidecar_launch_sha256: None` |
| Pin-only key | only `SidecarLaunchSha256` | `NotFound`, `IM002` |
| Non-string pin in launch mode | `REG_DWORD` | `RegistryType`, `IM001` |
| `file_sha256` | `b"abc"` | `ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad` |
| `check_launch_path_sha256` | matching / different / missing / unreadable | `Ok(())` / mismatch reason / unreadable reason |
| `spawn` with changed file and pin | digest taken, file modified | `InvalidLaunchPath` mismatch reason; no child |
| `spawn` with matching pin | digest matches | child spawns; test terminates it |
| `LaunchSpec::from_plan` | `Some` / `None` | copies the pin |
| ABI matching pin | mock's SHA-256 | connect succeeds |
| ABI wrong 64-hex | `"0" * 64` | host-only `IM001`; no child |
| ABI malformed | short, long, non-hex | host-only `IM001`; no child |

## Replay plan

- Not an ODBC entrypoint: no `ScenarioDefinition`, no
  `tools/sqlserver-baseline/` scenario, no `REQUIRED_SCENARIOS` entry, no
  `test-data/expected/*` change, and no SQL capture. Every case above is a Rust
  unit or ABI test, so `replay` and `portability` do not apply (nothing is
  replayed by the harness, and no baseline is read).
- No `PENDING_REPLAY` entry is added or removed.
- `DriverApi` methods: none.
- The fixture commit is expected red. Red reasons: the new host API names do
  not exist yet (`REGISTRY_SIDECAR_LAUNCH_SHA256`,
  `PROPERTY_SIDECAR_LAUNCH_SHA256`, `DriverConfig.sidecar_launch_sha256`,
  `ConfigError::InvalidLaunchSha256`, `recheck_launch_path(path, sha256)`,
  `platform::file_sha256`, `security::check_launch_path_sha256`,
  `LaunchPlan.sha256`, `LaunchSpec.sha256`), and the ABI launch tier fails at
  runtime because the built DLL ignores `SidecarLaunchSha256` (mismatch and
  malformed values connect instead of returning `IM001`).
- Green criteria: `cargo test -q -p flex-odbc --lib -- --test-threads=1` and
  `cargo test -q -p flex-odbc-abi-tests --test launch -- --test-threads=1`
  pass against a DLL built with `--features test-trust-roots`, plus the mock.

## Conflicts / pending

- **ADR 0021 decision 5's "no hash pin" sentence is superseded for the hash
  pin.** The ADR says "An Authenticode signature or a hash pin is not part of
  v1; the per-child SPKI pin and token are the authentication." This change
  adds the optional executable SHA-256 pin; Authenticode remains out of scope.
  The ADR is not rewritten here (ADR process: a changed decision is a new ADR
  or an amendment; the architect owns that). No ODBC reference is involved, so
  no `docs/archive/deferred.md` entry.
- **ADR 0021 decision 1's read set gains `SidecarLaunchSha256`.** The ADR lists
  five values; this change adds the optional pin to the launch read set. The
  verbatim historical quotes above are unchanged; the amendment is recorded in
  Design decisions.
- **The deferred entry is resolved by this change.** `DEF-2026-12-17-launch-executable-signature-pin`
  is in `docs/archive/deferred/archive/2026-12.md`; lane 2 owns `docs/archive/deferred/`, so
  this spec does not edit it.
- **The per-child SPKI pin remains not a driver-key value.** `SidecarLaunchSha256`
  is a distinct executable-file pin; ADR 0021 decision 9 and ADR 0008 decision
  12 are unchanged for the per-child SPKI pin.
- **Test-only fixture change.** `sdk/abi-tests/Cargo.toml` adds
  `sha2.workspace = true` under `[dev-dependencies]` to hash the mock. The
  production `sha2` dependency already exists in `sdk/Cargo.toml`.

## Documentation

The coder adds the following exact wording to `BUILD.md` and
`docs/developer/grpc-deployment.md` (formerly reached through the
`docs/grpc-deployment.md` redirect stub).

### `docs/developer/grpc-deployment.md`

Add this row to the Values table after the `SidecarIdleTimeoutMs` row:

```markdown
| `SidecarLaunchSha256` | no | optional SHA-256 pin of the launch executable: 64 hexadecimal characters (case-insensitive), ASCII-trimmed; absent, empty, or whitespace-only means no pin; read only in launch mode |
```

Replace the read-set paragraph with:

```markdown
Launch mode reads only `ProtocolType`, `SidecarLaunchExecutable`,
`SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, `SidecarIdleTimeoutMs`, and
`SidecarLaunchSha256`. A present value of any
other transport key is ignored there, even when it is malformed, so a key
switched to launch mode does not need its old endpoint or material values
removed.
```

Add this bullet to the Host-launched sidecar section after the "Present but
unusable is `IM001`." bullet:

```markdown
- **Optional executable hash pin.** `SidecarLaunchSha256` pins the launch
  executable's SHA-256. Absent, empty, or whitespace-only means no pin and the
  default behavior is unchanged. Otherwise the value is ASCII-trimmed and must
  be exactly 64 hexadecimal characters (case-insensitive); a malformed value is
  `IM001`. The host checks the path (absolute, existing file, DACL) first, then
  hashes the file and compares; a mismatch or an unreadable file is `IM001`
  before any process is created. The check runs again at every spawn, so a file
  changed after configuration discovery is refused. This is an executable-file
  pin, separate from the per-child server-certificate SPKI pin; Authenticode is
  not verified.
```

Add this optional line to the Host-launched sidecar example block:

```text
SidecarLaunchSha256       = <64 hex characters>   # optional
```

### `BUILD.md`

Add this row to the driver-key value table after the `SidecarIdleTimeoutMs`
row:

```markdown
| `SidecarLaunchSha256` | Optional in launch mode; SHA-256 pin of the launch executable: 64 hexadecimal characters (case-insensitive), ASCII-trimmed; absent, empty, or whitespace-only means no pin. A malformed value, a mismatch, or an unreadable file is `IM001`; the check runs at load and again at every spawn. |
```

Add this sentence to the `-Register` launch-mode paragraph after the sentence
that lists the values the script writes:

```markdown
`SidecarLaunchSha256` is an optional driver-key value set directly; `-Register`
does not write it.
```

Add this paragraph to the launch-mode description after the sentence "A
relative/missing executable, arguments that set `--bind`/`-bind` or contain
`{port}`, or an unparseable timeout is `IM001`.":

```markdown
`SidecarLaunchSha256` optionally pins the executable's SHA-256: absent or
empty means no pin; otherwise it must be 64 hexadecimal characters
(case-insensitive), and a malformed value, a mismatch, or an unreadable file
is `IM001` before any process is created. The check runs at configuration
load and again at every spawn.
```
