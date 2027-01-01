# ADR 0034 notes — Per-connection driver-key resolution for multiple registered driver names

Companion notes for [ADR 0034](../0034-multi-driver-key.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 7. Tests and documentation

- Unit tests in `sdk/src/config.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/info.rs`, and
  `sdk/src/odbc/setup_glue.rs` for identifier resolution (including canonical
  casing and the load-by-resolved-location path), the session map, binding and
  rebind, pre-connect attribute replay and record lifetime, configuration
  scope, and fallback.
- ABI tests in `sdk/abi-tests/tests/multi_driver_key.rs` registering two driver
  keys under the test ODBCINST root (default `flex-odbc` and a second key, for
  example `flex-odbc-alt`) pointing at two mock sidecars: `SQLConnect` to a DSN
  whose `Driver=` is the second key; `SQLDriverConnect` with
  `DRIVER=<second key>`, blank `DRIVER=`, and `DSN=`; two connections under one
  environment, one per key, each seeing its own `SqlGetInfo` override and
  `SqlDialect` normalization; a config-failed default environment with empty
  input (stored failure) and with a valid second key (connect succeeds);
  unusable second key `IM001`; setup-only second key `IM002`; unregistered
  second identifier falling back to `flex-odbc`; pre-connect forwarded
  attribute replay; `SQL_DRIVER_NAME` `"flex_odbc.dll"` on both keys unless
  overridden.
- A two-sidecar capability ABI test asserting `SQLGetFunctions`,
  `SQLGetInfo(SQL_SCROLL_OPTIONS)`, and `SQLNativeSql` differ per connection
  when the two mock sidecars advertise different capabilities.
- A wire test asserting the non-default session sends `set_env_attr` with the
  environment's stored ODBC version after `alloc_env` and before
  `alloc_connect`/`connect`.
- A second mock sidecar is required for the per-key hello advertisement test
  (the mock reads `MOCK_SIDECAR_GET_INFO_VALUES` at startup); one mock can serve
  both keys only when the test does not need different hello advertisements.
- No SQL Server baseline scenarios, no capture, no `REQUIRED_SCENARIOS` change:
  the behavior is host configuration resolution, not SQL Server behavior; the
  mock sidecar covers the wire.
- Docs: `docs/developer/grpc-deployment.md` (multiple driver keys, one session
  per (environment, driver key), one launched process per driver key,
  resolution rules, fallback, failure mapping) and `BUILD.md` (driver key
  naming and resolution for connections, fallback, `SQL_DRIVER_NAME`).

## Implementation slices (follow-up task `multi-driver-key-config`)

1. **Config resolution.** Add the shared identifier resolution in
   `sdk/src/config.rs` (explicit `DRIVER=` / DSN `Driver=` -> `resolve_driver_key`),
   canonicalize the resolved subkey name, add the load-by-resolved-location
   function, and use them from the connect path and the setup engine.
2. **Session map.** Split the per-driver-key state out of `Environment` into a
   session (channel, overrides, advertisement, normalizer, config failure, plan,
   request-id counter, launcher release flag); keep the default `flex-odbc`
   session established at `SQLAllocHandle(ENV)`; add get-or-establish for a
   non-default key at connect (sending `set_env_attr` with the stored ODBC
   version after `alloc_env`); update `dissolve` (per-session handshake
   deadline), `drop`, `restore_connections`, `release_launcher` (iterate every
   session), the request/notify paths, and the
   `connection_connected`/`connection_disconnected` routing to use the
   connection's bound session.
3. **Connection binding.** Bind `Connection` to a session; implement the full
   binding state machine (rollback on a failed `alloc_connect`, rebind on a
   later connect to another key, `SQLDisconnect` binding retention, reopen
   restore); replay recorded pre-connect forwarded attributes; define the
   record lifetime.
4. **Configuration scope.** Route `SQLGetInfo` overrides/advertisement, the
   default `SqlDialect`, and every capability read (`capabilities()`,
   `auth_capabilities()`, `supports_raw_sql()`, `unimplemented_functions()`,
   `sidecar_handle()`, cursor values, `SQL_TXN_CAPABLE`, `SQLGetFunctions`,
   `SQLNativeSql` raw mode, statement/catalog gates, cancel, connect) through
   the bound session; keep `SQL_DRIVER_NAME` `"flex_odbc.dll"`; clear
   `DbmsCache` on rebind.
5. **Setup engine and probe.** Bind the enumeration probe to `request.driver`;
   keep the Test button's `DRIVER=` and the prompt identity; move
   `report_config_failure` and `connect_precheck_error` after driver-key
   resolution.
6. **Tests and docs.** Unit tests, `sdk/abi-tests/tests/multi_driver_key.rs`
   (two mock sidecars for the capability and hello advertisement tests),
   `docs/developer/grpc-deployment.md`, `BUILD.md`, and the phase-6 spec
   amendment. The ABI fixture extends `DriverConfigFixture`
   (`crates/flex-odbc-test-support/src/driver_config.rs`) with a second-key
   helper; the follow-up task's `touches` list widens to include that file.
