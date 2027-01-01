# Registry-only driver configuration (Phase 5)

Task: `5-config-registry-only`. This is a configuration-contract change, not an
ODBC entrypoint: there is no SQL Server capture, no ODBC function reference
page, and no scenario/baseline work. The normative sources are the amended ADRs
and the architect's frozen contract quoted below. This spec adds no
`ScenarioDefinition`, changes no `function-baselines.json` / `query-baselines.json`,
adds no `REQUIRED_SCENARIOS` name, and changes no `PENDING_REPLAY` entry. The
oracle is the host unit, ABI, harness, and setup tests listed here. `sdk/`,
`setup/`, `crates/`, `test-harness/`, `samples/`, `scripts/`, `config/`, and the
ADRs are the coder's or the architect's; this spec is the tester's only
artifact.

## Reference

- `docs/adr/0007-grpc-transport.md` decision 1 (the selector and the removed
  property files) and decision 1a (the ODBCINST.INI driver key is the only
  source).
- `docs/adr/0008-grpc-auth.md` decision 1 (auth values and applicability) and
  decision 3 (bearer token material: the file source only).
- `docs/adr/0001-sidecar-per-environment.md` §5 (configuration).
- `docs/adr/0005-dsn-setup-dialog.md` §3 (declarative property schema).
- Frozen task contract (architect), quoted verbatim below.

There is no Microsoft ODBC function page for this change: the ODBC reference
does not define a driver's own configuration source. `IM001`/`IM002` keep the
meanings already digested in
`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`.

## Reference digest

Verbatim from the sources above. Do not paraphrase.

### Frozen contract (architect)

> 1. Source. The resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key (64-bit
> view) is the ONLY production configuration source. Remove
> `<dll>\config\driver.properties`, `<dll>\driver.properties`, the property-file
> parser, `FLEX_ODBC_CONFIG`, and `CONFIG_PATH_ENV`. The process CWD is never
> searched. Driver-key resolution (explicit lpszDriver/DRIVER=, DSN Driver=,
> path match, `flex-odbc` fallback) is unchanged.
> 2. Test seam. `FLEX_ODBC_ODBCINST_ROOT` is a registry path relative to HKCU
> (trim surrounding backslashes; empty/unset = production HKLM). When set, the
> ODBCINST.INI base is `HKCU\<value>` and the driver key resolves beneath it. It
> mirrors `FLEX_ODBC_ODBCINI_ROOT`, needs no elevation, is test/deployment-only,
> and is the replacement for `FLEX_ODBC_CONFIG`. Production never sets it. A set
> base with no driver subkey is `ConfigError::NotFound` (IM002), not a fallback.
> 3. Registry value names. All are REG_SZ; empty string = absent. Mapping from
> the former property key:
>    - implementation.cmd -> `SidecarCommand` (existing)
>    - protocol.type -> `ProtocolType` (existing)
>    - transport.type -> `TransportType`
>    - transport.endpoint -> `TransportEndpoint`
>    - transport.tls.ca -> `TransportTlsCa`
>    - transport.tls.cert -> `TransportTlsCert`
>    - transport.tls.key -> `TransportTlsKey`
>    - transport.tls.server_name -> `TransportTlsServerName`
>    - transport.token.file -> `TransportTokenFile`
>    - ipc.timeout.ms -> `IpcTimeoutMs` (decimal REG_SZ; absent = 30000; 0
>      disables; invalid/negative/empty = InvalidIpcTimeout IM001)
>    - setup.schema -> `SetupSchema` (existing)
>    - setup.provider -> `SetupProvider` (existing)
>    `transport.token` (literal) and `transport.token.env` are REMOVED: no
> registry value, unknown/ignored if present. Only the file token source
> survives. All other former `ipc.mode` behavior stays removed/ignored.
> 4. Validation semantics (unchanged except source): `TransportType`
> absent/empty = Pipe, case-insensitive pipe/grpc, other = InvalidTransportType
> IM001. Pipe requires `SidecarCommand` and `ProtocolType`, rejects non-empty
> `TransportEndpoint` and any TLS/token-file value as
> InapplicableTransportProperty IM001. Grpc requires `ProtocolType` and
> `TransportEndpoint`, rejects `SidecarCommand` as inapplicable IM001, requires
> cert+key together (IncompleteTlsIdentity IM001), and accepts the TLS values. A
> key with no connection values (only setup values and/or `IpcTimeoutMs`) is
> NotFound IM002. Setup-only values never make a usable config.
> 5. Base directory. `LoadedConfig.path` becomes `LoadedConfig.base`, the DLL
> directory (`platform::current_module_dir()`, empty when unknown). Relative
> `SidecarCommand` programs and relative TLS/token material paths resolve
> against `base`; the CWD is never the base. The setup engine's absolute-path
> rule is unchanged.
> 6. Errors. A missing driver key or a key with no connection values is
> `NotFound { key }` (IM002). Present-but-unusable is IM001:
> MissingRegistryValue { property, key } (renamed from
> MissingPropertyFromSources), RegistryOpen/RegistryEnum/RegistryRead/
> RegistryType, InvalidTransportType, InapplicableTransportProperty,
> InvalidIpcTimeout, IncompleteTlsIdentity, InvalidServerName, and the material
> errors. `ConfigError::Io` and `MissingPropertyFromSources` are removed.
> Config failures are still recorded on a host-only environment and reported by
> the four connect entrypoints.
> 7. Test infrastructure. Add a shared test-only `DriverConfigFixture`
> (crates/flex-odbc-test-support, using windows-sys) that creates a unique
> `HKCU\SOFTWARE\FlexOdbcTests\...` base, writes driver-key values (a helper may
> accept former dotted keys and map them), creates the driver subkey, sets
> `FLEX_ODBC_ODBCINST_ROOT`, and deletes the tree on drop. ABI tests,
> test-harness conformance, setup fixtures, and SDK unit tests use it (SDK unit
> tests may use a `pub(crate)` TestDriverKey in config.rs). No test needs
> elevation.
> 8. Scripts/deploy. `scripts/build-sdk.ps1` stops writing `driver.properties`,
> keeps staging `config\setup-schema.json`, and `-Register` writes
> `SidecarCommand` + `ProtocolType` + `SetupSchema` into the driver key.
> `scripts/test-dm.ps1` provisioning writes those three values and drops the
> staged-file requirement. CI needs no change unless it references a removed
> path (verify; it does not). `config/driver.properties` is deleted;
> `config/setup-schema.json` stays.
> 9. Docs. The architect is amending ADR 0001/0002/0005/0007/0008, BUILD.md,
> DEVELOPMENT.md, README.md, CLAUDE.md, docs/developer/grpc-deployment.md,
> docs/archive/odbcinst-config-plan.md, docs/archive/setup-dialog-plan.md, and
> docs/archive/deferred.md. `samples/rust-sample/README.md` is the coder's.

### ADR 0007 decision 1

> `TransportType` selects the transport, and a pipe configuration is fully
> specified by `SidecarCommand` and `ProtocolType` (ADR 0002 §7, roadmap D12).
> A remote transport is selected by the same value. All values are read from the
> resolved `ODBCINST.INI` driver key as `REG_SZ` strings; an empty value counts
> as absent:
>
> ```text
> TransportType      = pipe        # default when absent
> TransportType      = grpc
>
> # pipe only
> SidecarCommand     = <full command line>
> ProtocolType       = protobuf
>
> # grpc only
> TransportEndpoint  = https://host:port
> ProtocolType       = protobuf
> ```
>
> - `TransportType` is absent-means-`pipe`, so a driver key that omits it
>   selects pipe.
> - `ProtocolType` stays required and `protobuf` for both transports. The
>   serializer is the same; only the message channel differs.
> - `SidecarCommand` becomes conditional, not optional: it is required for
>   `TransportType=pipe` and must be absent for `TransportType=grpc`. A remote
>   configuration that also names a command is rejected rather than silently
>   launching a local process, so an operator cannot confuse a local and a
>   remote deployment.
> - `ipc.mode` is not a configuration key. It was required for
>   `TransportType=pipe` when this decision landed and was removed afterwards;
>   unknown registry values are ignored. `IpcTimeoutMs` applies to both: it is
>   the per-request deadline in either transport.
> - Configuration comes only from the driver key (decision 1a). The
>   `driver.properties` files and the `FLEX_ODBC_CONFIG` override no longer
>   exist.

### ADR 0007 decision 1a

> The resolved driver key is the sole production configuration source. There is
> no `driver.properties`, no `FLEX_ODBC_CONFIG`, and no property-file parser.
> Every former property key is a `REG_SZ` value under that key:
>
> | Registry value | Former property key |
> |---|---|
> | `SidecarCommand` | `implementation.cmd` |
> | `ProtocolType` | `protocol.type` |
> | `TransportType` | `transport.type` |
> | `TransportEndpoint` | `transport.endpoint` |
> | `TransportTlsCa` | `transport.tls.ca` |
> | `TransportTlsCert` | `transport.tls.cert` |
> | `TransportTlsKey` | `transport.tls.key` |
> | `TransportTlsServerName` | `transport.tls.server_name` |
> | `TransportTokenFile` | `transport.token.file` |
> | `IpcTimeoutMs` | `ipc.timeout.ms` |
> | `SetupSchema` | `setup.schema` |
> | `SetupProvider` | `setup.provider` |
>
> - The four pre-existing registry values (`SidecarCommand`, `ProtocolType`,
>   `SetupSchema`, `SetupProvider`) keep their names.
> - The base is `HKLM\SOFTWARE\ODBC\ODBCINST.INI` in the 64-bit view. A
>   test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`, names a registry path
>   relative to `HKCU` and is used only by the test tiers; production never sets
>   it. It mirrors `FLEX_ODBC_ODBCINI_ROOT` and needs no elevation.
> - Relative `SidecarCommand` programs and TLS/token material paths resolve
>   against the DLL directory, since no property file supplies a directory.
>   The process CWD is never used.
> - Secret material stays in files: `TransportTokenFile` and the TLS values are
>   paths. A literal token or an environment-variable token name is not a
>   registry value (ADR 0008 decision 3).

### ADR 0008 decision 1

> All authentication values live under the resolved `ODBCINST.INI` driver key
> (ADR 0007 decision 1a), alongside the transport values. They are `REG_SZ`
> strings and are accepted only when `TransportType=grpc`; any of them present
> under `TransportType=pipe` is `InapplicableTransportProperty` and fails
> environment allocation as `IM001`, the rule already applied to a `pipe`
> configuration that names `TransportEndpoint`.
>
> | Registry value | Former property key | Required | Shape |
> |---|---|---|---|
> | `TransportTlsCa` | `transport.tls.ca` | no (system roots when absent) | PEM file of trust roots |
> | `TransportTlsCert` | `transport.tls.cert` | conditional | PEM file, client certificate chain |
> | `TransportTlsKey` | `transport.tls.key` | conditional | PEM file, client private key |
> | `TransportTlsServerName` | `transport.tls.server_name` | no | DNS name (verification target; no SNI for an IP literal) |
> | `TransportTokenFile` | `transport.token.file` | no | file path; first line, ASCII-trimmed, is the token |
>
> - As with the other driver-key values, an empty value counts as absent.
> - A file path is absolute, or relative to the DLL directory (ADR 0007
>   decision 1a). The process CWD is never the base. No environment-variable or
>   `~` expansion is performed. (`SetupSchema` is deliberately not the model
>   here; the setup engine requires it to be absolute.)
> - Certificates, keys, and trust roots are **PEM only** in v1. DER, PKCS#12,
>   and the Windows certificate store are not read.
> - Every endpoint is `https`, so TLS material applies to loopback and remote
>   alike; there is no plaintext mode in which TLS keys would be inapplicable.
> - There is no `transport.tls.insecure`, no skip-verify flag, no cipher or ALPN
>   override, and no configurable minimum TLS version. ADR 0007 already rejects
>   unauthenticated TLS; a key that disables verification is not part of the
>   surface and must not be added by the client-auth task.

### ADR 0008 decision 3

> A bearer token is an opaque string presented by the client. Its only
> configuration source is `TransportTokenFile` (formerly `transport.token.file`):
> the value is a path, and the token is the file's first line with leading and
> trailing ASCII whitespace removed.
>
> If the value is non-empty but the file is unreadable, empty, or yields no
> token, allocation fails with `IM001`; it does not fall through to another
> source. A missing or empty value means no token is configured, which is valid
> only when mutual TLS is configured (decision 2).
>
> The former `transport.token` (a literal token string) and `transport.token.env`
> (the name of an environment variable) sources are removed. A literal secret
> does not belong in `ODBCINST.INI`, which is machine-readable and usually
> world-readable, and the environment is the weakest delivery channel (ADR 0007
> decision 4). The file source is the one an operator can ACL, and it is the
> only source that satisfies the loopback rule below, so keeping a single source
> removes the precedence question and the ambiguity between a file and an
> ambient override. A driver key that still carries a value named
> `TransportToken` or `TransportTokenEnv` is treated as an unknown value and
> ignored.
>
> **Loopback restriction.** For a loopback endpoint a bearer token may come only
> from `TransportTokenFile` (a dedicated file with deployment ACLs) or the
> deferred private bootstrap. Mutual TLS remains the required credential for a
> remote endpoint; the token is optional there (decision 2).
>
> This decision governs how the **host** obtains the token it presents. How the
> sidecar obtains and stores its expected copy, including private delivery for a
> loopback deployment, is a server-side provisioning concern (decision 9).
>
> - The token is sent as gRPC metadata `authorization: Bearer <token>` on every
>   `Call`, including the out-of-band cancel `Call`. It is never placed in a
>   `Request` or `Response` field.
> - The token is required for a loopback endpoint only when no client
>   certificate is configured. For a remote endpoint it is optional and never a
>   substitute for mutual TLS.
> - The token is read once at environment allocation. There is no refresh. An
>   expired or revoked token therefore surfaces mid-session as a `08S01`
>   authentication failure (decision 5), not as a reconnect.

### ADR 0001 §5

> The environment spawn uses the resolved `ODBCINST.INI` driver key, which is
> the only configuration source (ADR 0007 decision 1a). The former
> `FLEX_ODBC_CONFIG` override and `<dll>\config\driver.properties` /
> `<dll>\driver.properties` files are removed. A missing or invalid configuration
> is recorded on a host-only environment and reported by the connect
> entrypoints, rather than failing `SQLAllocEnv`; `ProtocolType=protobuf`
> remains required and the protocol version is negotiated in the envelope.

### ADR 0005 §3

> Connection properties are declared in a versioned JSON schema. Its path comes
> from the `ODBCINST.INI` driver key value `SetupSchema`; there is no
> property-file fallback (ADR 0007 decision 1a). Each property has:
>
> `key`, `label`, `type` (`string`, `int`, `bool`, `path`, `password`, `enum`),
> `required`, `default`, `choices`, `secret`, `group`, `help`.
>
> Properties are grouped; each `group` becomes a tab (pagination is by tab, with
> vertical scrolling inside a tab). The schema is read and validated without
> spawning a sidecar, so the dialog works even when the implementation command is
> broken.

## Post-change behavior matrix

The `Result` column is the frozen contract's mapping; `key` means the resolved
driver key (`HKCU\<root>\flex-odbc` under the test seam).

| Source state | `TransportType` | Other values | Result |
| --- | --- | --- | --- |
| driver key, complete | absent / empty / `pipe` / `PIPE` | `SidecarCommand`, `ProtocolType`; no endpoint/auth | pipe config; sidecar spawns |
| driver key, complete | absent / `pipe` | `SidecarCommand` missing | `MissingRegistryValue { property: "implementation.cmd", key }`, `IM001` |
| driver key, complete | absent / `pipe` | `ProtocolType` missing | `MissingRegistryValue { property: "protocol.type", key }`, `IM001` |
| driver key, complete | absent / `pipe` | non-empty `TransportEndpoint` | `InapplicableTransportProperty`, `IM001` |
| driver key, complete | absent / `pipe` | any of `TransportTlsCa`/`Cert`/`Key`/`ServerName`/`TokenFile` non-empty | `InapplicableTransportProperty`, `IM001` |
| driver key, complete | `grpc` | `ProtocolType`, `TransportEndpoint`, TLS/token-file values | gRPC config; host-only env with stored `IM001` when the feature is off, connect when on |
| driver key, complete | `grpc` | `TransportEndpoint` missing | `MissingRegistryValue { property: "transport.endpoint", key }`, `IM001` |
| driver key, complete | `grpc` | `ProtocolType` missing | `MissingRegistryValue { property: "protocol.type", key }`, `IM001` |
| driver key, complete | `grpc` | `SidecarCommand` non-empty | `InapplicableTransportProperty`, `IM001` |
| driver key, complete | `grpc` | `TransportTlsCert` xor `TransportTlsKey` | `IncompleteTlsIdentity`, `IM001` |
| driver key | `socket` / other | any | `InvalidTransportType`, `IM001` |
| driver key, complete | any | `IpcTimeoutMs` absent | `ipc_timeout_ms = 30000` |
| driver key, complete | any | `IpcTimeoutMs = 0` | deadline disabled |
| driver key, complete | any | `IpcTimeoutMs` negative / non-numeric / empty | `InvalidIpcTimeout`, `IM001` |
| driver key, only setup values | — | `SetupSchema` and/or `SetupProvider` | `NotFound { key }`, `IM002` |
| driver key, only timeout | — | `IpcTimeoutMs` (with or without setup values) | `NotFound { key }`, `IM002` |
| driver key missing | — | — | `NotFound { key }`, `IM002` |
| driver key, typed value | any | a required/read value is a non-string type (for example a DWORD `SidecarCommand`) | `RegistryType`, `IM001` |
| driver key, unknown values | any | `IpcMode`, `TransportToken`, `TransportTokenEnv`, any former dotted key | ignored; no error, no effect |
| no driver key, `FLEX_ODBC_CONFIG` set | — | a complete former property file | ignored; `NotFound`, `IM002` |
| `FLEX_ODBC_ODBCINST_ROOT` set | — | `\SOFTWARE\FlexOdbcTests\<unique>\` | base is `HKCU\SOFTWARE\FlexOdbcTests\<unique>` (surrounding backslashes trimmed) |
| `FLEX_ODBC_ODBCINST_ROOT` unset/empty | — | — | production base `HKLM\SOFTWARE\ODBC\ODBCINST.INI` (64-bit) |
| any resolved config | — | relative `SidecarCommand`/material path | resolves against `LoadedConfig.base` (the DLL directory), never the CWD |

`LoadedConfig.base` is `platform::current_module_dir()` or an empty path when
unknown. The environment's `config_base` (used by connection-string secret-file
resolution) receives the same `base`, replacing the former property-file
directory.

## Required test matrix

One line per test. Names are required intents; the coder may adjust names.
Assert SQLSTATE plus a message substring only; never pin full prose. The
process-global `FLEX_ODBC_ODBCINST_ROOT` replaces `FLEX_ODBC_CONFIG` and is
restored on drop.

### Shared fixture (`crates/flex-odbc-test-support/src/lib.rs`, `Cargo.toml`)

Add `DriverConfigFixture` with windows-sys: a unique
`HKCU\SOFTWARE\FlexOdbcTests\...` base, a writable driver subkey, REG_SZ and
DWORD writers, a former-dotted-key mapper, the `FLEX_ODBC_ODBCINST_ROOT` guard,
and tree deletion plus env restore on drop. It holds a process-wide lock for its
lifetime, replacing the per-binary `CONFIG_ENV_LOCK`; no elevation is needed.

- `fixture_creates_a_unique_base_and_sets_the_root_env` - two fixtures get
  different bases; `FLEX_ODBC_ODBCINST_ROOT` names the live one.
- `fixture_writes_reg_sz_values_under_flex_odbc` - `set("SidecarCommand", ...)`
  and `set("ProtocolType", ...)` are readable from `HKCU\<base>\flex-odbc`.
- `fixture_maps_former_dotted_property_keys` - `set_property("transport.tls.ca",
  ...)` writes `TransportTlsCa`; the mapping covers all twelve names.
- `fixture_set_u32_writes_a_dword` - the typed-value tests can write a DWORD.
- `fixture_empty_has_no_driver_key` - the base exists but `flex-odbc` does not.
- `fixture_drop_restores_the_previous_root_and_deletes_the_tree` - after drop the
  prior env value is back and the key tree is gone.

### `sdk/src/config.rs`

Move `TestKey` out of the test module to a `#[cfg(test)] pub(crate)`
`test_support::TestDriverKey` used by the `config.rs`, `ffi::env`,
`ffi::allocation`, and `ffi::connection` tests. It sets
`FLEX_ODBC_ODBCINST_ROOT`, offers `new()` (creates `flex-odbc`), `empty()`
(no subkey), `set`, `set_u32`, `create_subkey`, and deletes on drop.

Delete (property parser, file discovery, or literal/env token source):

- `config.rs::parses_the_minimal_format` - replaced by `registry_pipe_minimal_loads`.
- `config.rs::configured_timeout_is_used` - replaced by `registry_ipc_timeout_is_used`.
- `config.rs::zero_timeout_disables_the_deadline` - replaced by `registry_ipc_timeout_zero_disables`.
- `config.rs::negative_timeout_is_an_error` - replaced by `registry_ipc_timeout_invalid_is_im001`.
- `config.rs::non_numeric_timeout_is_an_error` - same replacement.
- `config.rs::empty_timeout_is_an_error` - same replacement, pinning the empty-is-invalid exception.
- `config.rs::trims_and_skips_comments_and_blank_lines` - no parser.
- `config.rs::splits_on_the_first_equals_only` - no parser.
- `config.rs::last_duplicate_wins` - no parser.
- `config.rs::missing_required_key_is_an_error` - replaced by `registry_pipe_missing_protocol_type_im001`.
- `config.rs::empty_value_counts_as_missing` - replaced by `registry_empty_value_counts_as_absent`.
- `config.rs::absent_transport_type_defaults_to_pipe` - replaced by `registry_pipe_minimal_loads`.
- `config.rs::empty_transport_type_defaults_to_pipe` - replaced by `registry_empty_transport_type_defaults_to_pipe`.
- `config.rs::explicit_pipe_transport_parses` - replaced by `registry_explicit_pipe_transport_loads`.
- `config.rs::transport_selector_is_case_insensitive` - replaced by `registry_transport_type_is_case_insensitive`.
- `config.rs::unknown_transport_selector_is_an_error_im001` - replaced by `registry_invalid_transport_type_im001`.
- `config.rs::grpc_parses_with_endpoint_and_protocol_only` - replaced by `registry_grpc_parses_endpoint_and_protocol`.
- `config.rs::grpc_without_endpoint_is_missing_transport_endpoint` - replaced by `registry_grpc_missing_endpoint_im001`.
- `config.rs::grpc_with_implementation_cmd_is_rejected_im001` - replaced by `registry_grpc_with_sidecar_command_im001`.
- `config.rs::grpc_with_ipc_mode_is_ignored` - replaced by `registry_unknown_values_are_ignored`.
- `config.rs::pipe_with_transport_endpoint_is_rejected_im001` - replaced by `registry_pipe_with_transport_endpoint_im001`.
- `config.rs::pipe_still_requires_implementation_cmd` - replaced by `registry_pipe_missing_sidecar_command_im001`.
- `config.rs::pipe_ipc_mode_socket_is_ignored_and_still_selects_pipe` - replaced by `registry_unknown_values_are_ignored`.
- `config.rs::pipe_without_ipc_mode_loads` - covered by `registry_pipe_minimal_loads`.
- `config.rs::grpc_still_requires_protocol_type` - replaced by `registry_grpc_missing_protocol_type_im001`.
- `config.rs::each_auth_key_is_inapplicable_to_pipe` - replaced by `registry_pipe_with_each_tls_and_token_file_value_im001` (five keys; the two token sources are gone).
- `config.rs::tls_cert_and_key_must_be_set_together` - replaced by `registry_grpc_cert_without_key_im001`.
- `config.rs::auth_values_empty_count_as_absent` - replaced by `registry_empty_value_counts_as_absent` (no token/token.env rows).
- `config.rs::driver_config_debug_redacts_the_token` - the literal token is removed; no config-level secret remains.
- `config.rs::token_precedence_selects_the_highest_source` - only the file source survives.
- `config.rs::env_override_is_the_first_candidate_and_required` - `FLEX_ODBC_CONFIG` and `config_candidates` are removed.
- `config.rs::decodes_utf16_and_utf8_bom_text` - no property-file decoding.
- `config.rs::registry_values_take_precedence_over_driver_properties` - no files.
- `config.rs::flex_odbc_config_still_wins_and_is_strict` - replaced by `flex_odbc_config_is_ignored`.
- `config.rs::partial_registry_falls_through_to_driver_properties` - no files.
- `config.rs::partial_registry_without_a_file_reports_the_missing_property` - replaced by `missing_registry_value_names_the_property_and_key`.
- `config.rs::registry_sidecar_command_with_file_grpc_is_rejected_im001` - replaced by `registry_grpc_with_sidecar_command_im001`.
- `config.rs::registry_setup_values_win_over_the_property_file` - replaced by `registry_setup_values_load`.
- `config.rs::setup_values_load_from_the_property_file_when_absent` - replaced by `registry_setup_values_absent_are_none`.
- `config.rs::registry_ipc_mode_alone_is_not_a_connection_config` - replaced by `registry_ipc_timeout_alone_is_not_found_im002` and `registry_setup_and_timeout_only_key_is_not_found_im002`.
- `config.rs::flex_odbc_config_missing_file_with_complete_registry_is_im002` - replaced by `flex_odbc_config_is_ignored`.

Keep, adapted to `TestDriverKey` and the registry-only loader:

- `config.rs::registry_only_resolution_uses_no_property_file` - reads the resolved key; no file candidates.
- `config.rs::invalid_transport_values_are_carried_through_unchanged` - `ProtocolType=carrier-pigeon` carried through; an unknown `IpcMode` is ignored.
- `config.rs::registry_ipc_mode_is_ignored` - a DWORD and a string `IpcMode` are ignored.
- `config.rs::test_key_is_removed_when_dropped` - the fixture's cleanup guarantee.
- `config.rs::driver_identifier_prefers_the_explicit_value` - unchanged.
- `config.rs::driver_key_resolves_by_exact_description` - unchanged.
- `config.rs::driver_key_resolves_by_registered_driver_path` - unchanged.
- `config.rs::unknown_driver_and_missing_base_fall_back_to_flex_odbc` - unchanged.
- `config.rs::non_string_driver_value_is_skipped_during_path_matching` - unchanged.
- `config.rs::load_for_driver_reads_sidecar_and_setup_from_the_resolved_key` - unchanged intent.
- `config.rs::setup_only_values_do_not_satisfy_the_connection_config` - unchanged.
- `config.rs::registry_typed_required_value_classifies_as_im001` - unchanged.
- `config.rs::registry_only_complete_entry_has_no_failure` - unchanged.

Add:

- `config.rs::registry_pipe_minimal_loads` - `SidecarCommand` + `ProtocolType`, no `TransportType`: pipe, command/protocol set, endpoint `None`, timeout 30000.
- `config.rs::registry_empty_transport_type_defaults_to_pipe` - empty `TransportType` is absent.
- `config.rs::registry_explicit_pipe_transport_loads` - `TransportType=pipe` loads.
- `config.rs::registry_transport_type_is_case_insensitive` - `PIPE`/`GRPC`.
- `config.rs::registry_invalid_transport_type_im001` - `socket` is `InvalidTransportType`, `IM001`.
- `config.rs::registry_pipe_missing_sidecar_command_im001` - `MissingRegistryValue` names `implementation.cmd` and the key.
- `config.rs::registry_pipe_missing_protocol_type_im001` - names `protocol.type`.
- `config.rs::registry_pipe_with_transport_endpoint_im001` - inapplicable endpoint.
- `config.rs::registry_pipe_with_each_tls_and_token_file_value_im001` - the five remaining auth values; the literal/env token names are ignored instead.
- `config.rs::registry_grpc_parses_endpoint_and_protocol` - gRPC with endpoint/protocol; command `None`.
- `config.rs::registry_grpc_missing_endpoint_im001` - `MissingRegistryValue` names `transport.endpoint`.
- `config.rs::registry_grpc_missing_protocol_type_im001` - names `protocol.type`.
- `config.rs::registry_grpc_with_sidecar_command_im001` - inapplicable command.
- `config.rs::registry_grpc_cert_without_key_im001` - `IncompleteTlsIdentity`.
- `config.rs::registry_grpc_tls_and_token_file_accepted` - CA/cert/key/server-name/token-file values populate `grpc_auth`.
- `config.rs::registry_empty_value_counts_as_absent` - every value except `IpcTimeoutMs`.
- `config.rs::registry_ipc_timeout_is_used` - `IpcTimeoutMs=1500` yields 1500.
- `config.rs::registry_ipc_timeout_zero_disables` - 0 yields `None`.
- `config.rs::registry_ipc_timeout_invalid_is_im001` - `-1`, `soon`, and empty are `InvalidIpcTimeout`, `IM001`.
- `config.rs::registry_ipc_timeout_alone_is_not_found_im002` - only `IpcTimeoutMs`.
- `config.rs::registry_setup_and_timeout_only_key_is_not_found_im002` - setup values plus `IpcTimeoutMs`.
- `config.rs::registry_setup_values_load` - `SetupSchema`/`SetupProvider` populate the config when the connection values are present.
- `config.rs::registry_setup_values_absent_are_none` - a complete pipe key with no setup values leaves both `None`.
- `config.rs::registry_missing_driver_key_is_not_found_im002` - `empty()` base.
- `config.rs::odbcinst_root_without_a_driver_key_is_not_found_im002` - a set base with no `flex-odbc` subkey is not a fallback.
- `config.rs::registry_unknown_values_are_ignored` - `IpcMode`, `TransportToken`, `TransportTokenEnv`, and a dotted former key have no effect.
- `config.rs::flex_odbc_config_is_ignored` - an empty registry plus a complete `FLEX_ODBC_CONFIG` file is `NotFound`, `IM002`.
- `config.rs::odbcinst_root_override_selects_the_hkcu_base` - set root yields `HKCU\<value>`.
- `config.rs::odbcinst_root_surrounding_backslashes_are_trimmed` - `\A\B\` becomes `A\B`.
- `config.rs::odbcinst_root_unset_uses_the_production_hklm_base` - `RegistryBase::production()` fields; no key is opened.
- `config.rs::base_is_the_dll_directory` - `LoadedConfig.base == platform::current_module_dir().unwrap_or_default()`.
- `config.rs::missing_registry_value_names_the_property_and_key` - the message contains the former property name and the resolved key; `IM001`.

### `sdk/src/odbc/ffi/env.rs`

Replace every `ConfigGuard`/`write_config` with `TestDriverKey`; the assertions
stay except the two noted. `set_env_attr_*` tests that call `handles::alloc_env`
directly are unchanged.

- `env.rs::alloc_handle_env_missing_config_returns_a_handle` - empty base; host-only env.
- `env.rs::alloc_handle_env_missing_config_stores_im002` - stored `IM002`; message names the key (not `could not find driver.properties`).
- `env.rs::alloc_handle_env_invalid_property_stores_im001` - registry with `SidecarCommand` only; stored `IM001` names `protocol.type`.
- `env.rs::alloc_handle_env_unsupported_protocol_type_stores_im001` - `ProtocolType=carrier-pigeon`.
- `env.rs::grpc_config_allocates_host_only_env_with_stored_im001` - registry gRPC config.
- `env.rs::grpc_with_ipc_mode_allocates_host_only_im001` - an unknown `IpcMode` value does not change the `grpc`/not-implemented message.
- `env.rs::grpc_config_connect_reports_stored_im001` - registry gRPC config.
- `env.rs::grpc_non_protobuf_protocol_is_rejected_before_grpc_not_implemented` - registry.
- `env.rs::grpc_tls_config_connects_and_installs_the_sidecar` - registry values; material paths absolute.
- `env.rs::rejected_first_call_leaves_a_host_only_env_with_08001` - registry fixture.
- `env.rs::mid_session_authentication_rejection_reports_08s01` - registry fixture.
- `env.rs::established_timeout_keeps_the_session_alive` - `IpcTimeoutMs=200`.
- `env.rs::explicit_pipe_transport_spawns_and_round_trips` - registry.
- `env.rs::alloc_handle_env_spawn_failure_after_valid_config_still_returns_sql_error` - registry with a missing command.
- `env.rs::config_failure_does_not_poison_a_later_env` - empty base env, drop that fixture after allocation, then a second fixture with the mock.
- `env.rs::alloc_handle_env_non_not_found_io_stores_im001` - delete; no `ConfigError::Io` from config.

Add:

- `env.rs::alloc_handle_env_typed_registry_value_stores_im001` - a DWORD `SidecarCommand` stores `IM001` (replaces the deleted Io test).
- `env.rs::alloc_handle_env_flex_odbc_config_is_not_a_source` - an empty base plus a complete former property file stores `IM002`.

### `sdk/src/odbc/ffi/allocation.rs`

- `allocation.rs::config_failed_environment` (helper) - replaces the missing
  `FLEX_ODBC_CONFIG` file with an empty `TestDriverKey`; the five tests keep
  their names and assertions.

### `sdk/src/odbc/ffi/connection.rs`

- `connection.rs::config_failed_dbc` (helper) - `unusable=false` uses an empty
  `TestDriverKey`; `unusable=true` uses a key with `SidecarCommand` only.
- `connection.rs::connect_config_failed_dbc_returns_im002` - message assertion
  changes from `could not read` to the resolved key.
- `connection.rs::driver_connect_config_failed_dbc_returns_im002` - same
  message assertion change.
- `connection.rs::connect_config_failed_dbc_returns_im001`,
  `connectw_...`, `driver_connectw_...`,
  `connect_empty_server_...`, `driver_connect_empty_string_...`,
  `driver_connect_argument_error_precedes_config_failure`,
  `config_failed_dbc_has_no_record_before_connect`,
  `repeated_connect_on_config_failed_dbc_is_idempotent`,
  `config_failure_precedes_dsn_resolution` - keep; fixture-only change.

### `sdk/src/transport.rs`

`DriverConfig::parse` is removed; the `material` module's `config()`/
`grpc_config()` helpers build `DriverConfig` directly (or through a
`#[cfg(test)]` builder in `config.rs`).

- `transport.rs::loopback_requires_a_credential` - keep; builder.
- `transport.rs::loopback_rejects_env_and_literal_tokens` - delete; the sources
  do not exist. The file-source acceptance half is covered by
  `token_file_first_line_is_ascii_trimmed`.
- `transport.rs::remote_requires_mutual_tls` - replace with
  `remote_requires_mutual_tls_and_accepts_the_file_token`; drop the env/literal
  token cases.
- `transport.rs::token_file_first_line_is_ascii_trimmed` - keep; builder.
- `transport.rs::selected_token_source_does_not_fall_through` - delete; there is
  no precedence.
- `transport.rs::relative_material_paths_resolve_against_the_config_directory` -
  rename to `..._against_the_base_directory`; behavior unchanged.
- `transport.rs::malformed_pem_is_im001`, `empty_material_file_is_im001`,
  `malformed_key_is_im001` - keep; builder.
- `transport.rs::grpc_endpoint_grammar_*`, `classify_*` - unchanged.

### `sdk/src/ipc/grpc.rs`

- `grpc.rs::plan_for` (helper) - builds `DriverConfig` directly instead of
  parsing property text; `token_is_sent_on_every_call_including_cancel`,
  `tls_with_configured_ca_and_server_name_opens_a_channel`,
  `untrusted_or_mismatched_server_certificate_is_an_establish_failure`,
  `mutual_tls_presents_the_client_certificate`,
  `mid_session_authentication_rejection_is_fatal` keep their assertions.

### `sdk/src/odbc/auth.rs`

- `auth.rs::driver_config_debug_redacts_every_auth_secret` - replace with
  `auth_material_debug_redacts_every_auth_secret`: keep the connection-material
  sentinels; drop the `DriverConfig::parse`/`transport.token` part.
- Connection-string token tests - superseded by `8-auth-bare-value-surface` and
  `8-auth-bare-value-impl`. `BearerToken`/`BearerTokenFile`/`BearerTokenEnv`
  are removed credential keys (the literal key is `AccessToken`), so
  `token_source_precedence_is_file_env_literal`,
  `selected_token_source_does_not_fall_through`,
  `secret_file_is_first_line_ascii_trimmed`, and
  `relative_secret_paths_resolve_against_the_config_directory` do not survive
  that contract; do not preserve them in the registry-only migration. The
  surviving static-credential tests use `AccessToken` and `ApiKey` literals.

### `sdk/abi-tests/tests/connect.rs` and `sdk/abi-tests/tests/auth_abi.rs`

- Replace `ConfigOverride` and `CONFIG_ENV_LOCK` with `DriverConfigFixture`
  (which serializes `FLEX_ODBC_ODBCINST_ROOT`); `with_mock` writes
  `SidecarCommand`/`ProtocolType` (and `IpcTimeoutMs` where used) through it.
- Migrate every inline `driver.properties` write (about forty tests) to the
  fixture mechanically; no assertion changes.
- `sdk/abi-tests/tests/auth_abi.rs::cancel_handle_interrupts_a_hung_connect_through_the_dll` - the
  `ipc.timeout.ms=5000` value becomes `IpcTimeoutMs=5000`.
- `sdk/abi-tests/tests/connect.rs::config_missing_file_surfaces_im002_on_connect` - empty fixture
  base instead of a missing file; the `IM002` assertion stays.
- `sdk/abi-tests/tests/connect.rs::config_invalid_property_surfaces_im001_on_connect` - fixture with
  `SidecarCommand` only; the `IM001`/`protocol.type` assertion stays.
- `sdk/abi-tests/tests/connect.rs::config_unsupported_protocol_surfaces_im001_on_connect` - fixture
  with `ProtocolType=carrier-pigeon`.
- `sdk/abi-tests/tests/connect.rs::config_missing_file_surfaces_im002_through_wide_diag`,
  `config_invalid_property_surfaces_im001_through_wide_diag`,
  `config_failure_precedes_empty_connection_string`,
  `config_failed_handles_free_without_a_sidecar` - fixture-only changes.
- `DriverConfigFixture::unusable()` (helper) - writes a `SidecarCommand`-only
  fixture instead of a file.

### `sdk/abi-tests/tests/auth_abi.rs`

- `auth_abi.rs::with_mock` (helper) - `DriverConfigFixture` with
  `SidecarCommand`/`ProtocolType`; all seven tests keep their assertions.

### `test-harness`

- `test-harness/src/lib.rs::SidecarConfig` - replace the temp
  `driver.properties` and `FLEX_ODBC_CONFIG` with `DriverConfigFixture`;
  `new`, `new_with_timeout`, `from_command`, and `from_command_with_timeout`
  keep their signatures; `ipc.timeout.ms` becomes `IpcTimeoutMs`; expose the
  fixture's temp directory (or a `set_setup(schema, provider)` helper) so the
  prompt tests can stage the schema; keep `report`/`pidfile`.
- `test-harness/src/grpc_conformance.rs::GrpcConfig` - replace the temp
  `driver.properties` and `FLEX_ODBC_CONFIG` with `DriverConfigFixture`; write
  `TransportType`/`TransportEndpoint`/`ProtocolType`/TLS/token-file values
  (material paths stay absolute); `GrpcConfigOptions` is unchanged.
- `test-harness/src/dm.rs` - the comment that says `FLEX_ODBC_CONFIG` is never
  touched describes a variable that no longer exists; state current behavior.
- `test-harness/tests/connection_driver_connect_prompt.rs::Fixture::new` - set
  `SetupSchema`/`SetupProvider` through the fixture; `sidecar.config.parent()`
  becomes the fixture's temp directory; all prompt tests keep their assertions.
- `test-harness/tests/setup_config_dsn.rs::build_fixture` - write
  `SidecarCommand`/`ProtocolType`/`SetupSchema`/`SetupProvider` through
  `DriverConfigFixture`; drop `CONFIG_ENV` (`FLEX_ODBC_CONFIG_MODE` stays); all
  tests keep their assertions.
- `test-harness/tests/setup_connection_tester.rs::a_discovery_or_spawn_failure_is_an_inline_failure`
  - use an empty fixture for discovery failure and a fixture with a
  non-existent `SidecarCommand` for spawn failure; drop `CONFIG_ENV`.
- `test-harness/tests/setup_provider.rs::config_with` - compiles unchanged
  (`DriverConfig` fields are unchanged).
- `test-harness/tests/dm_cli.rs` - drop the stale
  `.env_remove("FLEX_ODBC_CONFIG")`.
- `test-harness/tests/grpc_conformance.rs` - all fourteen tests keep their
  assertions with the `GrpcConfig` fixture swap.

### `setup/src/config_dsn.rs`

- `config_dsn.rs::fixture` - create `SidecarCommand`/`ProtocolType`/`SetupSchema`
  through `DriverConfigFixture` instead of `driver.properties`/`FLEX_ODBC_CONFIG`;
  `ODBCINI_ROOT_ENV` and `CONFIG_MODE_ENV` stay; the two tests
  (`add_with_a_window_lets_the_dialog_collect_the_name`,
  `headless_add_without_a_name_still_fails`) keep their assertions.
- `setup/Cargo.toml` - add `flex-odbc-test-support` as a dev-dependency.

## Expected outcomes

No capture exists; the expectation column is the architect-frozen mapping. The
config-failure reporting shape is unchanged from
`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`.

| Call | Condition | Return | SQLSTATE | Match |
| --- | --- | --- | --- | --- |
| `SQLAllocHandle(ENV)` | driver key missing or no connection values | `SQL_SUCCESS`, host-only env | none (stored) | architect |
| `SQLAllocHandle(ENV)` | present-but-unusable config | `SQL_SUCCESS`, host-only env | none (stored) | architect |
| `SQLAllocHandle(ENV)` | valid registry config | `SQL_SUCCESS`, sidecar spawned | none | architect |
| `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)` | config-failed env | `SQL_SUCCESS` | none | architect (unchanged) |
| `SQLAllocHandle(DBC)` | config-failed env | `SQL_SUCCESS`, host-only DBC | none | architect (unchanged) |
| `SQLAllocHandle(STMT/DESC)` | config-failed DBC | `SQL_ERROR` | `08003` | architect (unchanged) |
| `SQLConnect` / `SQLConnectW` | missing key or no connection values | `SQL_ERROR` | `IM002` | architect |
| `SQLConnect` / `SQLConnectW` | present-but-unusable config | `SQL_ERROR` | `IM001` | architect |
| `SQLDriverConnect` / `SQLDriverConnectW` | missing key or no connection values, including an empty input | `SQL_ERROR` | `IM002` | architect |
| `SQLDriverConnect` / `SQLDriverConnectW` | present-but-unusable config, including an empty input | `SQL_ERROR` | `IM001` | architect |
| `SQLGetDiagRec` / `SQLGetDiagRecW(DBC, 1)` | after a failed connect | `SQL_SUCCESS` | stored state | architect |
| `SQLFreeHandle(DBC/ENV)` | config-failed | `SQL_SUCCESS` | none | architect (unchanged) |
| `SQLAllocHandle(ENV)` | gRPC config, feature off | `SQL_SUCCESS`, host-only env | stored `IM001` naming `grpc` | architect |
| `SQLAllocHandle(ENV)` | gRPC config, feature on | `SQL_SUCCESS`, connected session | none | architect |

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none. There is no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` name, no query case, no baseline entry, and no
  export-table entry, so `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: host unit, ABI, harness, and setup tests only; no `step_matches`.
- Commands: `cargo test -q -p flex-odbc -- --test-threads=1`,
  `cargo test -q -p flex-odbc-setup -- --test-threads=1`,
  `cargo test -q -p flex-odbc-abi-tests -- --test-threads=1` (after
  `cargo build -p flex-odbc`), and
  `cargo test -q -p flex-odbc-test-harness -- --test-threads=1`; then the
  full `.\scripts\test.ps1`.

## Doc/comment surfaces and ownership split

Coder (code, code-owned comments, fixtures, scripts, and the sample README):

- `sdk/src/config.rs` - module doc, `CONFIG_FILE`, `CONFIG_PATH_ENV`,
  `PROPERTY_*`, `TRANSPORT_AUTH_PROPERTIES`, `parse_properties`, the file
  discovery/decoding helpers, `RegistryValues`/`has_any_value`,
  `RegistryBase::production` (the `FLEX_ODBC_ODBCINST_ROOT` seam),
  `LoadedConfig.base`, and the tests above.
- `sdk/src/error.rs` - `NotFound { key }`, `MissingRegistryValue`,
  `Io`/`MissingPropertyFromSources` removal, the `sql_state` match, and the
  message tests.
- `sdk/src/lib.rs` - the `config` module doc line.
- `sdk/src/odbc/ffi/env.rs` - `loaded.base` in `set_config_base` and
  `CommandSpec::parse`, the `alloc_env` doc comment, and the tests.
- `sdk/src/odbc/ffi/allocation.rs`, `sdk/src/odbc/ffi/connection.rs` - test
  helpers and the message assertions.
- `sdk/src/odbc/ffi/diagnostics.rs` - the config-failure message assertion
  (`could not find driver.properties` no longer exists).
- `sdk/src/transport.rs` - token plan (file only), `InapplicableLoopbackTokenSource`
  removal, `UnsetTokenEnvironment` removal, path-base wording, and tests.
- `sdk/src/ipc/grpc.rs` - the `plan_for` builder and the file-token
  `InvalidTokenValue` property name.
- `sdk/src/odbc/auth.rs` - the redaction test only; connection-string auth is
  unchanged.
- `crates/flex-odbc-test-support/src/lib.rs`, `Cargo.toml` - the fixture and
  windows-sys.
- `sdk/abi-tests/tests/{connect,auth_abi}.rs` - fixture migration.
- `test-harness/src/{lib,grpc_conformance,dm}.rs`,
  `test-harness/tests/{setup_config_dsn,setup_connection_tester,setup_provider,connection_driver_connect_prompt,dm_cli}.rs`.
- `setup/src/config_dsn.rs`, `setup/Cargo.toml`.
- `scripts/build-sdk.ps1` - stop writing `driver.properties`; keep staging
  `config\setup-schema.json`; `-Register` writes `SidecarCommand` +
  `ProtocolType` + `SetupSchema`.
- `scripts/test-dm.ps1` - provision those three values; drop `$Config` from
  `Test-StagedSetup`.
- `config/driver.properties` - delete; `config/setup-schema.json` stays.
- `samples/rust-sample/README.md` - replace the `config/driver.properties` /
  `FLEX_ODBC_CONFIG` instructions with the registered driver-key values.

Architect (documentation):

- ADR 0001/0002/0005/0007/0008 (already amended in the working tree).
- `BUILD.md` (lines 72-81, 127), `DEVELOPMENT.md` (lines 42, 66, 366),
  `README.md` (the transport note, lines 38-44), `CLAUDE.md` (lines 55,
  205-206),
  `docs/developer/grpc-deployment.md` (line 44), `docs/archive/odbcinst-config-plan.md`,
  `docs/archive/setup-dialog-plan.md` (line 201), `docs/archive/deferred.md`.
- Outside the frozen list: `docs/handoff.md` (line 99) and
  `docs/architecture/code-map.md` also name `FLEX_ODBC_CONFIG`; the architect
  can refresh them separately.

## Conflicts / pending

- **No capture and no reference page.** Driver configuration sources are not
  defined by the ODBC reference and cannot be produced through the SQL Server
  Driver Manager, so there is no reference/capture conflict to escalate.
- **Settled architect decisions, not conflicts.** Removing `transport.token`
  (literal) and `transport.token.env` is ADR 0008 decision 3; removing
  `FLEX_ODBC_CONFIG`, the two `driver.properties` files, and the parser is
  ADR 0007 decision 1a and frozen contract item 1. No test keeps either as a
  supported source; the only `FLEX_ODBC_CONFIG` test is the negative
  `flex_odbc_config_is_ignored`.
- **`IpcTimeoutMs` empty is invalid, not absent.** This is a frozen exception
  to "empty string = absent" (contract item 3); the test pins it.
- **Mechanical consequences, not open questions.** With only the file token
  source, `InapplicableLoopbackTokenSource` and `UnsetTokenEnvironment` become
  unreachable and their tests are deleted; `InvalidTokenValue` remains for the
  token file. `ConfigError::MissingProperty` may remain only as an internal
  guard in `build_grpc_client_plan`; no test asserts it, and the endpoint's
  absence is already `MissingRegistryValue`/`IM001`.
