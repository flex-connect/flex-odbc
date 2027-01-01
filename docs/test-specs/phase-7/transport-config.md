# Transport selection configuration (`transport.type`, Phase 7)

Task: `7-transport-config` (design-review G4). Branch: `feat/transport-config`.
Frozen fixture and contract for the coder; this task adds configuration
plumbing only.

There is no ODBC entrypoint and no SQL Server capture: `driver.properties` is
not defined by the ODBC reference. The normative sources are ADR 0007 decision
1 and design-review finding G4, quoted verbatim below, plus the architect's
settled decisions in "Frozen design". No SQL Server scenario, no
`function-baselines.json` / `query-baselines.json` change, no
`REQUIRED_SCENARIOS` change, no query case, and no export-table entry changes.
The oracle is the host unit tests listed here.

## Reference

- `docs/adr/0007-grpc-transport.md` decision 1 (selector).
- `docs/architecture/design-review.md` finding G4 (lines 102-120).
- `docs/adr/0002-ipc-concurrency-cancellation.md` §7 (`ipc.mode` is pipe-only).
- `docs/archive/roadmap.md` D12.
- SQLSTATE `IM001`: Microsoft ODBC Programmer's Reference, Appendix A, as
  already recorded verbatim in
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md` ("Reference digest").

## Reference digest

Verbatim from ADR 0007 decision 1. Do not paraphrase.

### 1. The selector is a separate `transport.type`; `ipc.mode` stays pipe-only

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
>
> The shape of the new keys is decided here; parsing, validation, docs, and the
> `implementation.cmd`/spawn conditionality are the follow-up task
> `7-transport-config` (G4). Until that task lands, the host keeps rejecting any
> non-`pipe` mode and requiring a command.

Verbatim from design-review G4:

> ### G4 — medium — configuration has no transport selector; `implementation.cmd` is mandatory and `ipc.mode` is validated to `pipe` at env allocation
>
> - **Problem / failure scenario:** ADR 0002 §7 says gRPC is "not an `ipc.mode`"
>   (`docs/adr/0002-ipc-concurrency-cancellation.md:217-237`), but the config
>   surface has no other discriminator, and the required-key set forces every
>   deployment to name an executable. A remote deployment has no command, so
>   environment allocation fails before a transport can be chosen. Spawning one
>   session per environment may also not fit a shared remote channel.
> - **Fix (smallest):** this is a "record what must be decided" finding. Add an
>   explicit `transport` (or `implementation.kind`) selector in the gRPC ADR and
>   make `implementation.cmd`/spawn conditional on the pipe transport; keep
>   `ipc.mode=pipe` as the pipe transport's own setting. One small config/plumbing
>   PR after the ADR; no behaviour change until then.

Applicable SQLSTATE rule (Appendix A, as quoted in the phase-6 spec):

> | IM001 | Driver does not support this function | All ODBC functions except: **SQLAllocHandle** **SQLDataSources** **SQLDrivers** **SQLFreeHandle** **SQLGetFunctions** |

Consequence: a configuration that is present but unusable stores `IM001` on the
environment at `SQLAllocHandle(SQL_HANDLE_ENV)` and reports it from the connect
entrypoints on the DBC, never from `SQLAllocHandle` itself. This is the existing
config-failure path (`Environment::record_config_failure` /
`record_config_state` and `report_config_failure`), unchanged.

## Frozen design (architect-settled)

1. **Keys.** Add `transport.type` and `transport.endpoint` to the property-file
   parser. `transport.type` is property-file-only: there is no ODBCINST.INI
   value. Absent or empty means `pipe`; accept `pipe` and `grpc`
   case-insensitively; any other non-empty value is a config error. Empty
   values are treated as absent for every new key, matching the existing
   `file_value` filter.
2. **`protocol.type`** stays required for both transports, from the registry
   `ProtocolType` or the file. `alloc_env` still rejects a non-`protobuf` value
   with stored `IM001`; that value check stays at `alloc_env`, not in the
   parser.
3. **`transport.type=pipe`.**
   - `implementation.cmd` (registry `SidecarCommand` or file) is required; a
     pipe config missing it still gets `MissingProperty("implementation.cmd")`
     (`MissingPropertyFromSources` through the loader).
   - `ipc.mode` (registry `IpcMode` or file) is required; a pipe config missing
     it still gets `MissingProperty("ipc.mode")`.
   - `transport.endpoint` is not allowed in a pipe config; a present non-empty
     value is a config error (`IM001`).
   - `implementation_cmd`/`ipc_mode` resolve to `Some`; `transport_endpoint`
     resolves to `None`.
4. **`transport.type=grpc`.**
   - `transport.endpoint` is required; missing or empty is
     `MissingProperty("transport.endpoint")` (`IM001`).
   - `implementation.cmd` is rejected, whether it comes from the file or the
     registry `SidecarCommand`.
   - `ipc.mode` is rejected, whether it comes from the file or the registry
     `IpcMode`. `ipc.mode` is pipe-only (ADR 0007 decision 1, ADR 0002 §7).
   - `protocol.type` is still required.
   - `implementation_cmd`/`ipc_mode` resolve to `None`; `transport_endpoint`
     resolves to `Some`.
5. **Model.** `DriverConfig` gains `transport_type: TransportType`
   (`enum TransportType { Pipe, Grpc }`, `Debug, Clone, Copy, PartialEq, Eq`),
   `implementation_cmd: Option<String>`, `ipc_mode: Option<String>`, and
   `transport_endpoint: Option<String>`. `protocol_type`, `ipc_timeout_ms`,
   `setup_schema`, and `setup_provider` are unchanged. The registry value set
   is unchanged (no new registry value).
6. **Error variants.** Add two `ConfigError` variants:
   - an invalid `transport.type` selector (carries the offending value);
   - a property that is not applicable to the selected transport (carries the
     offending property key and value; used for `transport.endpoint` with
     pipe and for `implementation.cmd`/`ipc.mode` with grpc).
   Both classify `IM001` in `ConfigError::sql_state()`. The match in
   `sql_state()` is exhaustive, so the new variants must be listed there.
   Suggested shapes (fields may be adjusted; tests assert SQLSTATE and
   message substrings, not the variant shape): `InvalidTransportType(String)`
   and `InapplicableTransportProperty { property: &'static str, value: String }`.
7. **Environment allocation.** With `transport.type=grpc`, `alloc_env` never
   parses `implementation.cmd` and never spawns. It returns the host-only
   environment `SQL_SUCCESS` with a stored config failure `IM001` whose message
   names `grpc` and "not implemented", exactly like today's unsupported
   `ipc.mode`. A later connect attempt reports the stored failure
   (`SQL_ERROR`/`IM001` on the DBC), as it does for any stored config failure.
   With pipe, behavior is unchanged: `ipc.mode` must be `pipe` (stored `IM001`
   otherwise), `protocol.type` must be `protobuf` (stored `IM001` otherwise),
   then `CommandSpec` parse plus spawn as today. Spawn/handshake/`alloc_env`
   failures still return `SQL_ERROR` with no ENV handle and stderr details.
8. **`alloc_env` ordering.** For pipe, the existing order is kept: transport
   dispatch (pipe) → `ipc.mode` → `protocol.type` → command parse/spawn. For
   grpc, validate `protocol.type` first (so a non-`protobuf` value is still
   rejected for both transports), then store the grpc-not-implemented `IM001`.
   See "Conflicts / pending" for this ordering choice.
9. **Registry/file interaction.** Registry values still win per key. There is
   no registry `transport.type`, so the selector is always the file value (or
   the pipe default). A registry `SidecarCommand` or `IpcMode` combined with a
   file `transport.type=grpc` is therefore the inapplicable-property error from
   decision 6, not a silent override.
10. **Docs.** The behavior change updates the docs listed under "Docs that must
    change"; the architect applies them.

## Behavior matrix

| `transport.type` | `implementation.cmd` | `ipc.mode` | `transport.endpoint` | `protocol.type` | Parse result | Model |
| --- | --- | --- | --- | --- | --- | --- |
| absent | present | present | absent | present | pipe config | `Pipe`, cmd `Some`, mode `Some`, endpoint `None` |
| empty | present | present | absent | present | pipe config (empty = absent) | as above |
| `pipe` / `PIPE` | present | present | absent | present | pipe config | as above |
| any other value | any | any | any | any | error, `IM001` | none |
| pipe | missing/empty | present | absent | present | `MissingProperty("implementation.cmd")`, `IM001` | none |
| pipe | present | missing/empty | absent | present | `MissingProperty("ipc.mode")`, `IM001` | none |
| pipe | present | present | present | present | inapplicable `transport.endpoint`, `IM001` | none |
| pipe | present | present | empty | present | pipe config (empty = absent) | as above |
| grpc / `GRPC` | absent/empty file, no registry | absent/empty file, no registry | present | present | grpc config | `Grpc`, cmd `None`, mode `None`, endpoint `Some` |
| grpc | present (file or registry `SidecarCommand`) | absent | present | present | inapplicable `implementation.cmd`, `IM001` | none |
| grpc | absent | present (file or registry `IpcMode`) | present | present | inapplicable `ipc.mode`, `IM001` | none |
| grpc | absent | absent | missing/empty | present | `MissingProperty("transport.endpoint")`, `IM001` | none |
| grpc | absent | absent | present | missing/empty | `MissingProperty("protocol.type")`, `IM001` | none |

`ipc.timeout.ms` parses and applies in both transports (`0` disables), unchanged.
`setup.schema` / `setup.provider` precedence and behavior are unchanged.

## Expected outcomes

No capture exists; the expectation column is the reference/architect mapping.

| Call / condition | Return | SQLSTATE | Match |
| --- | --- | --- | --- |
| parse: absent/empty `transport.type` | pipe config | none | architect |
| parse: `transport.type=PIPE`/`GRPC` | accepted, case-insensitive | none | architect |
| parse: unknown `transport.type` | error | `IM001` | architect |
| parse: grpc missing `transport.endpoint` | error | `IM001` | architect |
| parse: grpc with `implementation.cmd` / `ipc.mode` | error | `IM001` | architect |
| parse: pipe with `transport.endpoint` | error | `IM001` | architect |
| parse: pipe missing `implementation.cmd` | `MissingProperty` | `IM001` | unchanged |
| parse: pipe missing `ipc.mode` | `MissingProperty` | `IM001` | unchanged |
| parse: either transport missing `protocol.type` | `MissingProperty` | `IM001` | unchanged |
| `SQLAllocHandle(ENV)`, any config parse error | `SQL_SUCCESS`, host-only ENV | stored `IM001` | reference-derived |
| `SQLAllocHandle(ENV)`, grpc config (protobuf) | `SQL_SUCCESS`, host-only ENV, no sidecar | stored `IM001`, message names `grpc`/not implemented | architect |
| `SQLAllocHandle(ENV)`, grpc config with non-protobuf `protocol.type` | `SQL_SUCCESS`, host-only ENV | stored `IM001`, message names `protocol.type` | unchanged check, new ordering |
| `SQLAllocHandle(ENV)`, pipe valid config | `SQL_SUCCESS`, sidecar spawned | none | unchanged |
| `SQLAllocHandle(ENV)`, pipe unsupported `ipc.mode` | `SQL_SUCCESS`, host-only ENV | stored `IM001`, message names `ipc.mode` | unchanged |
| `SQLAllocHandle(ENV)`, pipe non-protobuf `protocol.type` | `SQL_SUCCESS`, host-only ENV | stored `IM001`, message names `protocol.type` | unchanged |
| `SQLAllocHandle(ENV)`, pipe spawn/handshake/`alloc_env` failure | `SQL_ERROR`, no ENV handle, stderr | none (no handle) | unchanged |
| `SQLSetEnvAttr(SQL_ATTR_ODBC_VERSION)` on host-only ENV | `SQL_SUCCESS` | none | unchanged |
| `SQLAllocHandle(DBC)` on host-only ENV | `SQL_SUCCESS`, host-only DBC | none | unchanged |
| `SQLConnect`/`SQLDriverConnect` on grpc-config DBC | `SQL_ERROR` | `IM001`, message names `grpc` | architect |
| `SQLConnect`/`SQLDriverConnect` on any config-error DBC | `SQL_ERROR` | stored `IM001` | unchanged |
| `SQLGetDiagRec`/`SQLGetDiagRecW(DBC, 1)` | `SQL_SUCCESS` | stored state | unchanged |

## Required tests

One line per test. Names are the required intents; the coder may adjust names.
Assert only the SQLSTATE plus that the message contains the offending key or
value; do not pin full prose. Tests that touch `FLEX_ODBC_CONFIG` keep the
existing `EnvGuard`/`ConfigGuard` clear-on-drop pattern; registry tests keep
the throwaway `HKCU\SOFTWARE\FlexOdbcTests\<unique>` `TestKey`.

### `sdk/src/config.rs` unit tests

- `absent_transport_type_defaults_to_pipe` - a minimal valid config without `transport.type` parses as `TransportType::Pipe`, cmd/mode `Some`, endpoint `None`.
- `empty_transport_type_defaults_to_pipe` - `transport.type=` behaves like absent; pipe config.
- `explicit_pipe_transport_parses` - `transport.type=pipe` with cmd/mode parses; model fields as pipe.
- `transport_selector_is_case_insensitive` - `PIPE` and `GRPC` parse as their lowercase forms.
- `unknown_transport_selector_is_an_error_im001` - `transport.type=socket` yields the invalid-selector error with value `socket` and `sql_state() == "IM001"`.
- `grpc_parses_with_endpoint_and_protocol_only` - `transport.type=grpc` + `transport.endpoint` + `protocol.type` parses; `implementation_cmd == None`, `ipc_mode == None`, `transport_endpoint == Some`.
- `grpc_without_endpoint_is_missing_transport_endpoint` - grpc with no endpoint yields `MissingProperty("transport.endpoint")`; an empty value behaves the same.
- `grpc_with_implementation_cmd_is_rejected_im001` - grpc plus a file `implementation.cmd` yields the inapplicable-property error, message contains `implementation.cmd`, `IM001`.
- `grpc_with_ipc_mode_is_rejected_im001` - grpc plus a file `ipc.mode` yields the inapplicable-property error, message contains `ipc.mode`, `IM001`.
- `pipe_with_transport_endpoint_is_rejected_im001` - pipe plus a non-empty `transport.endpoint` yields the inapplicable-property error, message contains `transport.endpoint`, `IM001`; an empty endpoint is ignored.
- `pipe_still_requires_implementation_cmd` - pipe with no cmd yields `MissingProperty("implementation.cmd")`.
- `pipe_still_requires_ipc_mode` - pipe with no `ipc.mode` yields `MissingProperty("ipc.mode")`.
- `grpc_still_requires_protocol_type` - grpc with endpoint but no `protocol.type` yields `MissingProperty("protocol.type")`.
- `registry_sidecar_command_with_file_grpc_is_rejected_im001` - a `TestKey` with `SidecarCommand` and a file `transport.type=grpc` + endpoint + protocol yields the inapplicable-property error naming `implementation.cmd` (or `SidecarCommand`), `IM001`.
- `registry_ipc_mode_with_file_grpc_is_rejected_im001` - the same with `IpcMode`, message contains `ipc.mode` (or `IpcMode`), `IM001`.
- `existing_resolution_tests_use_option_fields` - update `parses_the_minimal_format`, `trims_and_skips_comments_and_blank_lines`, `splits_on_the_first_equals_only`, `last_duplicate_wins`, `registry_only_resolution_uses_no_property_file`, `registry_values_take_precedence_over_driver_properties`, `flex_odbc_config_still_wins_and_is_strict`, `partial_registry_falls_through_to_driver_properties`, `invalid_transport_values_are_carried_through_unchanged`, `load_for_driver_reads_sidecar_and_setup_from_the_resolved_key`, and `registry_only_complete_entry_has_no_failure` for `Option` cmd/mode and the default `Pipe` selector; values and behavior are unchanged.

### `sdk/src/error.rs` unit tests

- `invalid_transport_type_classifies_as_im001` - the invalid-selector variant returns `IM001`.
- `inapplicable_transport_property_classifies_as_im001` - the inapplicable-property variant returns `IM001`.

### `sdk/src/odbc/ffi/env.rs` unit tests

- `grpc_config_allocates_host_only_env_with_stored_im001` - a grpc config (`transport.type=grpc`, endpoint, `protocol.type=protobuf`) yields `SQLAllocHandle(ENV) == SQL_SUCCESS`, a non-null handle, `env.sidecar == None`, and a stored `IM001` whose message names `grpc` and "not implemented".
- `grpc_config_connect_reports_stored_im001` - allocate DBC on that host-only ENV, call a connect entrypoint (`SQLConnect` or `SQLDriverConnect`), get `SQL_ERROR`, DBC diag record 1 `IM001`, the message names `grpc`, and no sidecar is spawned.
- `grpc_non_protobuf_protocol_is_rejected_before_grpc_not_implemented` - the same grpc config with `protocol.type=carrier-pigeon` stores `IM001` naming `protocol.type`, establishing the ordering in "Frozen design" 8.
- `explicit_pipe_transport_spawns_and_round_trips` - a config with `transport.type=pipe` plus the mock sidecar command/mode spawns and completes a `SQLSetEnvAttr` round trip with `SQL_SUCCESS` and no stored failure.
- Existing pipe tests stay green without modification of their config text (they omit `transport.type`): `alloc_handle_env_missing_config_returns_a_handle`, `alloc_handle_env_missing_config_stores_im002`, `alloc_handle_env_invalid_property_stores_im001`, `alloc_handle_env_non_not_found_io_stores_im001`, `alloc_handle_env_unsupported_ipc_mode_stores_im001`, `alloc_handle_env_unsupported_protocol_type_stores_im001`, `alloc_handle_env_spawn_failure_after_valid_config_still_returns_sql_error`, `config_failure_does_not_poison_a_later_env`, and the `set_env_attr_*` tests.

### Compile fallout

`DriverConfig` is constructed by field in test helpers outside `config.rs`:
`sdk/src/setup/engine.rs` (`config_with`) and
`test-harness/tests/setup_provider.rs` (`config_with`). Update both literals to
the new fields with a consistent pipe config (`transport_type: Pipe`,
`implementation_cmd`/`ipc_mode` `Some`, `transport_endpoint: None`);
they are setup-value fixtures, not transport tests.

## Replay plan

- `DriverApi` methods needed: none.
- Replay test location and scenario filter: unchanged.
- `PENDING_REPLAY` entries this spec adds or removes: none.
- Scenario outcomes: none. There is no `ScenarioDefinition`, no
  `REQUIRED_SCENARIOS` name, no query case, no baseline entry, and no
  export-table entry. `every_flex_portable_scenario_is_replayed_or_pending`,
  `pending_entries_name_real_flex_portable_scenarios`, and
  `replayable_scenarios_are_the_expected_set` stay green.
- Assertions: host unit tests only; no `step_matches`.

## Docs that must change with the behavior (architect)

- `BUILD.md` configuration section: replace "`ipc.mode=pipe` is the only
  accepted transport" with the `transport.type` selector (default `pipe`),
  the conditional `implementation.cmd`/`ipc.mode`, and the `grpc` endpoint
  shape; note grpc is not implemented and `ipc.mode` stays pipe-only.
- `README.md` transport note (around lines 35-39): same selector summary;
  `grpc` is future work with its own security model (ADR 0007).
- `config/driver.properties`: add a commented `# transport.type=pipe` default
  beside the existing keys; leave the sample command/mode lines.
- `CLAUDE.md` configuration bullet (around lines 204-207): state the
  `transport.type` default, conditional command/mode, and that `grpc` selects
  no spawn and is not implemented.
- `docs/archive/roadmap.md` D12: record that `transport.type` is the selector and
  `ipc.mode` remains pipe-only; grpc remains unimplemented.

Do not change the sample `implementation.cmd` examples in `BUILD.md`: pipe is
still the default, so they remain valid.

## Conflicts / pending

- **Ordering choice (not settled by ADR 0007).** The ADR does not state whether
  a grpc config with a non-`protobuf` `protocol.type` is rejected for
  `protocol.type` or for grpc-not-implemented. This spec freezes the order as
  `protocol.type` first, so "alloc_env still rejects non-`protobuf` for both
  transports" holds. The architect should confirm; the alternative is one
  `grpc`-named message for any grpc config.
- **ADR gap, architect-settled.** ADR 0007 lists `transport.endpoint` as
  "grpc only" but does not explicitly say a pipe config rejects it; the
  architect settled rejection, recorded here. Likewise `transport.type` being
  property-file-only (no ODBCINST.INI value) is an architect decision, not in
  the ADR.
- **`ipc.timeout.ms` with grpc.** It parses and applies to both per the ADR,
  but no grpc transport exists, so the value is only stored until grpc is
  implemented. No test asserts a grpc deadline.
- **No conflict with a capture.** No capture exists for `driver.properties`,
  so nothing to escalate.
