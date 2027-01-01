# Remove `ipc.mode` from the driver configuration (Phase 5)

Task: `5-config-remove-ipc-mode`. This is a configuration-contract change, not an
ODBC entrypoint: there is no SQL Server capture and no ODBC function reference
page. The normative sources are ADR 0007 decision 1, ADR 0002 §7, roadmap D12,
and the architect's frozen task goal quoted below. This spec adds no
`ScenarioDefinition`, changes no `function-baselines.json` / `query-baselines.json`,
adds no `REQUIRED_SCENARIOS` name, and changes no `PENDING_REPLAY` entry. The
oracle is the host unit and ABI tests listed here. `sdk/`, `setup/` fixtures,
`test-harness/` fixtures, `config/driver.properties`, `scripts/build-sdk.ps1`,
and `samples/rust-sample/README.md` are the coder's; this spec is the tester's
only artifact.

## Reference

- `docs/adr/0007-grpc-transport.md` decision 1 (transport selector).
- `docs/adr/0002-ipc-concurrency-cancellation.md` §7 (`ipc.mode` is pipe-only).
- `docs/archive/roadmap.md` D12 (pipe is the only implemented transport).
- Frozen task goal (architect), quoted in "Reference digest".

## Reference digest

Verbatim from the sources above. Do not paraphrase.

### ADR 0007 decision 1

> ### 1. The selector is a separate `transport.type`; `ipc.mode` stays pipe-only
>
> `ipc.mode` remains the pipe transport's own setting and keeps its single
> accepted value, `pipe` (ADR 0002 §7, roadmap D12). A remote transport is
> selected by a new top-level key:
>
> ```properties
> transport.type = pipe        # default when absent
> transport.type = grpc
>
> # pipe only
> implementation.cmd = <full command line>
> ipc.mode = pipe
> protocol.type = protobuf
>
> # grpc only
> transport.endpoint = https://host:port
> protocol.type = protobuf
> ```
>
> - `transport.type` is absent-means-`pipe`, so every existing
>   `driver.properties` is valid unchanged and every current deployment keeps
>   its behavior.
> - `protocol.type` stays required and `protobuf` for both transports. The
>   serializer is the same; only the message channel differs.
> - `implementation.cmd` becomes conditional, not optional: it is required for
>   `transport.type=pipe` and must be absent for `transport.type=grpc`. A
>   remote configuration that also names a command is rejected rather than
>   silently launching a local process, so an operator cannot confuse a local
>   and a remote deployment.
> - `ipc.mode` is required only for `transport.type=pipe`. `ipc.timeout.ms`
>   applies to both: it is the per-request deadline in either transport.

### ADR 0002 §7

> `ipc.mode=pipe` remains the only implemented and accepted value. Anything else
> fails environment allocation.

### Roadmap D12

> **D12 — pipe is the only implemented transport.** `transport.type` is the
> transport selector: `pipe` when absent, or `grpc`. `ipc.mode=pipe` is the pipe
> transport's own setting and is not a transport switch. Only `pipe` is
> implemented; a `grpc` configuration parses and validates (requiring
> `transport.endpoint`, rejecting `implementation.cmd`/`ipc.mode`) but allocates
> a host-only environment reporting `IM001`.

### Frozen task goal (architect)

> remove the `ipc.mode` property entirely. Delete `DriverConfig.ipc_mode`,
> `REGISTRY_IPC_MODE`, `RegistryValues.ipc_mode`, the registry read, and the
> pipe-only validation in `alloc_env`, so a pipe config is selected solely by
> `transport.type` absent-or-`pipe` plus `implementation.cmd` (and
> `protocol.type=protobuf`). Unknown property keys are ignored, so existing
> configs that still set `ipc.mode=pipe` keep loading; a non-pipe value is
> ignored rather than rejected, and a grpc config that sets `ipc.mode` is also
> ignored (no longer an inapplicable-property error).

**Supersession, not a conflict.** The frozen task goal deliberately removes the
`ipc.mode` requirement that ADR 0007 decision 1, ADR 0002 §7, and D12 still
state. The architect owns updating those four documents in the same change
("Doc/comment surfaces and ownership"). No capture exists, so there is nothing
to escalate; the removal is the architect's settled decision.

## Frozen post-removal contract

1. **Selection.** A pipe configuration is selected solely by `transport.type`
   absent or `pipe` (case-insensitive) plus `implementation.cmd` and
   `protocol.type`. `ipc.mode` does not participate in selection in either
   transport.
2. **Required keys.** Pipe requires `implementation.cmd` and `protocol.type`;
   it still rejects a non-empty `transport.endpoint` and any gRPC auth key. gRPC
   requires `transport.endpoint` and `protocol.type`; it still rejects
   `implementation.cmd` and (for pipe) `transport.endpoint`. `ipc.mode` is
   neither required nor rejected for either transport.
3. **Ignored-key semantics.** `ipc.mode` is an unknown property key after this
   change. The property parser already ignores unknown keys, so
   `ipc.mode=pipe`, `ipc.mode=socket`, `ipc.mode=grpc`, or any other value
   parses and loads with no error and no effect. A pipe file with a non-pipe
   value selects pipe. A gRPC file with `ipc.mode` parses with no
   `InapplicableTransportProperty` error.
4. **Registry fall-through and `has_any_value`.** `IpcMode` is no longer read
   from the driver key. It does not participate in registry precedence, is not
   type-checked (a `REG_SZ` or `REG_DWORD` `IpcMode` is ignored, never a
   `RegistryType`/`RegistryRead` error), and is removed from
   `RegistryValues::has_any_value`, which becomes
   `[sidecar_command, protocol_type]` only. Consequence: a driver key that sets
   only `IpcMode` (plus setup values) and no property file is now
   `ConfigError::NotFound` (`IM002`), not a missing-property `IM001`; with a
   file present the file still supplies the missing keys (fall-through
   unchanged).
5. **`alloc_env`.** The pipe path drops only the `ipc.mode` validation block;
   ordering becomes `protocol.type` → `CommandSpec::parse` → spawn. The gRPC
   path is unchanged: `protocol.type` first, then the gRPC branch (host-only
   `IM001` naming `grpc` when the feature is off). No transport behavior
   changes: pipe still spawns and round-trips, and the existing gRPC tests stay
   green.
6. **Model and constants.** `DriverConfig.ipc_mode`, `RegistryValues.ipc_mode`,
   and `REGISTRY_IPC_MODE` are deleted; `DriverConfig` is constructed without
   the field. `ipc.timeout.ms` is unchanged.
7. **Backward compatibility.** An existing `driver.properties` that still sets
   `ipc.mode=pipe` loads and selects pipe unchanged. The checked-in
   `config/driver.properties` and the `scripts/build-sdk.ps1` generated file
   drop the line, but fixtures that keep it remain valid and are useful
   ignored-key regressions.

## Behavior matrix (post-removal)

| `transport.type` | `implementation.cmd` | `ipc.mode` | `transport.endpoint` | `protocol.type` | Result |
| --- | --- | --- | --- | --- | --- |
| absent / `pipe` / `PIPE` | present | any value or absent | absent | `protobuf` | pipe config, spawns |
| absent / `pipe` | present | `socket` | absent | `protobuf` | pipe config, spawns (value ignored) |
| absent / `pipe` | present | absent | absent | `protobuf` | pipe config, spawns |
| absent / `pipe` | missing | any | absent | `protobuf` | `MissingProperty("implementation.cmd")`, `IM001` |
| absent / `pipe` | present | any | present | `protobuf` | inapplicable `transport.endpoint`, `IM001` |
| `grpc` | absent | any value or absent | present | `protobuf` | gRPC config; host-only `IM001` when feature off, connect when on |
| `grpc` | present | any | present | `protobuf` | inapplicable `implementation.cmd`, `IM001` |
| any | any | any | any | missing / non-`protobuf` | `MissingProperty("protocol.type")` / stored `IM001` |
| registry `IpcMode` only, no file | — | present | — | — | `NotFound`, `IM002` |

## Required test matrix

One line per test. Names are required intents; the coder may adjust names.
Assert SQLSTATE plus a message substring only; never pin full prose. Tests that
set `FLEX_ODBC_CONFIG` keep the existing `EnvGuard`/`ConfigGuard`
clear-on-drop pattern; registry tests keep the throwaway
`HKCU\SOFTWARE\FlexOdbcTests\<unique>` `TestKey` (use
`platform::registry::write_u32` for the DWORD case).

### Removed tests (delete)

- `sdk/src/config.rs::pipe_still_requires_ipc_mode` - the key is no longer required.
- `sdk/src/config.rs::grpc_with_ipc_mode_is_rejected_im001` - the key is no longer inapplicable to gRPC.
- `sdk/src/config.rs::registry_ipc_mode_with_file_grpc_is_rejected_im001` - the registry value is no longer read or rejected.
- `sdk/src/odbc/ffi/env.rs::alloc_handle_env_unsupported_ipc_mode_stores_im001` - there is no unsupported mode.

### Added regression tests

- `config.rs::pipe_ipc_mode_socket_is_ignored_and_still_selects_pipe` - (a) a pipe file with `ipc.mode=socket` parses `Ok`, `TransportType::Pipe`, cmd/protocol set, no error.
- `config.rs::pipe_without_ipc_mode_loads` - (b) a pipe file with no `ipc.mode` parses `Ok`; this is the minimal pipe config.
- `config.rs::grpc_with_ipc_mode_is_ignored` - a gRPC file with `ipc.mode=pipe` parses `Ok`, `TransportType::Grpc`, endpoint `Some`, no inapplicable-property error.
- `env.rs::grpc_with_ipc_mode_allocates_host_only_im001` - (c) `SQLAllocHandle(ENV)` on a gRPC config with `ipc.mode=pipe` returns `SQL_SUCCESS` with a host-only env and a stored `IM001` whose message names `grpc`/"not implemented", not `ipc.mode`.
- `config.rs::registry_ipc_mode_is_ignored` - (d) a `TestKey` with `SidecarCommand`/`ProtocolType` plus `IpcMode` written as a DWORD loads as pipe with no `RegistryType` error; a string `IpcMode=socket` has no effect.
- `config.rs::registry_ipc_mode_alone_is_not_a_connection_config` - a `TestKey` with only `IpcMode` (no file) yields `ConfigError::NotFound` (`IM002`), pinning the `has_any_value` change; with a complete file it falls through and loads.
- `sdk/abi-tests/tests/connect.rs::config_unsupported_protocol_surfaces_im001_on_connect` - (e) repurpose the former `config_unsupported_transport_surfaces_im001_on_connect`: write `implementation.cmd=sidecar.exe\nprotocol.type=carrier-pigeon\n`, then assert the host-only DBC's connect returns `SQL_ERROR` and `SQLGetDiagRec(DBC, 1)` is `IM001` naming `protocol.type`.

### Compile fallout and fixture updates

- Every config test asserting `config.ipc_mode` or setting `REGISTRY_IPC_MODE` drops that assertion/line; this includes `parses_the_minimal_format`, `trims_and_skips_comments_and_blank_lines`, `splits_on_the_first_equals_only`, `last_duplicate_wins`, `registry_values_take_precedence_over_driver_properties`, `flex_odbc_config_still_wins_and_is_strict`, `partial_registry_falls_through_to_driver_properties`, `load_for_driver_reads_sidecar_and_setup_from_the_resolved_key`, `registry_only_complete_entry_has_no_failure`, and `registry_setup_values_win_over_the_property_file`.
- `config.rs::invalid_transport_values_are_carried_through_unchanged` keeps `protocol_type=carrier-pigeon` carried through and now asserts `IpcMode=socket` is ignored rather than carried.
- `sdk/src/setup/engine.rs::config_with` and `test-harness/tests/setup_provider.rs::config_with` drop the `ipc_mode` field from their `DriverConfig` literals; setup values are unchanged.
- Fixture property strings may keep `ipc.mode=pipe` (ignored-key regression): `test-harness/src/lib.rs`, `test-harness/tests/setup_config_dsn.rs`, `test-harness/tests/setup_connection_tester.rs`, `setup/src/config_dsn.rs`, `sdk/src/odbc/ffi/connection.rs`, `sdk/abi-tests/tests/auth_abi.rs`, and the many fixtures across `sdk/abi-tests/tests/`. They need no change beyond the (e) test.

## Expected outcomes

No capture exists; the expectation column is the architect-frozen mapping.

| Condition | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| parse: pipe with `ipc.mode=socket` | `Ok`, `Pipe` | none | architect |
| parse: pipe without `ipc.mode` | `Ok`, `Pipe` | none | architect |
| parse: gRPC with `ipc.mode=pipe` | `Ok`, `Grpc` | none | architect |
| parse: pipe missing `implementation.cmd` | `MissingProperty` | `IM001` | unchanged |
| parse: pipe with `transport.endpoint` | inapplicable property | `IM001` | unchanged |
| parse: gRPC with `implementation.cmd` | inapplicable property | `IM001` | unchanged |
| registry: `IpcMode` present, any type | ignored, loads | none | architect |
| registry: only `IpcMode`, no file | `NotFound` | `IM002` | architect |
| `SQLAllocHandle(ENV)`, pipe with `ipc.mode=socket` | `SQL_SUCCESS`, sidecar spawned | none | architect |
| `SQLAllocHandle(ENV)`, gRPC with `ipc.mode=pipe`, feature off | `SQL_SUCCESS`, host-only env | stored `IM001` naming `grpc` | architect |
| `SQLAllocHandle(ENV)`, pipe non-`protobuf` | `SQL_SUCCESS`, host-only env | stored `IM001` naming `protocol.type` | unchanged |
| `SQLConnect`/`SQLDriverConnect` on an unusable-config DBC | `SQL_ERROR` | `IM001` | unchanged |
| `SQLGetDiagRec(DBC, 1)` | `SQL_SUCCESS` | stored state | unchanged |

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none. There is no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` name, no query case, no baseline entry, and no
  export-table entry, so `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: host unit and ABI tests only; no `step_matches`.

## Doc/comment surfaces and ownership

Coder (code and code-owned comments/fixtures):

- `sdk/src/config.rs` - module doc (drop `IpcMode`), `REGISTRY_IPC_MODE`,
  `DriverConfig.ipc_mode`, `RegistryValues.ipc_mode`, `has_any_value`, the
  `resolve` pipe/gRPC branches, `read_registry`, and the tests above.
- `sdk/src/odbc/ffi/env.rs` - the `alloc_env` doc comment and the pipe
  `ipc.mode` validation block.
- `sdk/src/ipc/mod.rs` - the module comment sentence naming `ipc.mode`; state
  current behavior only, no history.
- `sdk/abi-tests/` - the (e) test and fixtures.
- `test-harness/` fixtures (`src/lib.rs`, `tests/setup_provider.rs`,
  `tests/setup_config_dsn.rs`, `tests/setup_connection_tester.rs`).
- `setup/src/config_dsn.rs` test fixture.
- `config/driver.properties` - drop `ipc.mode=pipe` and the `ipc.mode` mention
  in the gRPC comment.
- `scripts/build-sdk.ps1` - drop the generated `ipc.mode=pipe` line.
- `samples/rust-sample/README.md` - drop `ipc.mode=pipe` from the sample block.

Architect (documentation):

- `README.md` (transport note around line 42).
- `BUILD.md` (lines 11, 68, 77, 104: drop the `IpcMode` registry value and the
  `ipc.mode` required/inapplicable wording).
- `DEVELOPMENT.md` (lines 62, 103).
- `CLAUDE.md` (configuration bullet around line 211).
- `docs/adr/0002-ipc-concurrency-cancellation.md` §7.
- `docs/adr/0007-grpc-transport.md` decision 1 (and its context and rejected-
  alternative references to `ipc.mode`).
- `docs/developer/grpc-deployment.md` (line 51).
- `docs/archive/roadmap.md` D12 (lines 301-313).
- `docs/archive/deferred.md` stale status line at line 2505 (`ipc.mode=pipe` remains the
  pipe's own setting). The code-map observation at line 468 is a git-ignored
  refresh, not a tracked edit.

## Conflicts / pending

- **Deliberate supersession.** The frozen task goal removes `ipc.mode`, while
  ADR 0007 decision 1, ADR 0002 §7, and D12 still require it. This is the
  architect's decision and the architect owns those edits; the spec records it
  so the coder does not treat the stale ADR text as the contract.
- **`has_any_value` consequence.** Dropping `IpcMode` from `has_any_value`
  changes a registry-only `IpcMode` entry from missing-property `IM001` to
  `NotFound` `IM002`. This follows mechanically from removing the value; it is
  frozen here as intended, not a capture conflict.
- **No capture.** `driver.properties` and the Windows registry are not defined
  by the ODBC reference, so there is no reference/capture conflict to escalate.
