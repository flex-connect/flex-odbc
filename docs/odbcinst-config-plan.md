# ODBCINST.INI configuration — scope (issue #3)

Status: complete (2026-12-08). Contract: issue #3 and this file. The
`IM002`/`IM001` diagnostic follow-up landed as `6-config-bad-driver-diagnostic`
(2026-12-06); the registry-only change `5-config-registry-only` removed the
property-file fallback and `FLEX_ODBC_CONFIG`, so the driver key is the sole
source (ADR 0007 decision 1a).

## Architecture constraint (read first)

The driver resolves its configuration during `SQLAllocHandle(SQL_HANDLE_ENV)`,
because that call spawns the sidecar (`sdk/src/odbc/ffi/env.rs::alloc_env`).
Two consequences bound this slice:

1. **Config discovery failures are handle-bearing at connect.** A missing or
   unusable driver entry does not fail `SQLAllocHandle(SQL_HANDLE_ENV)`: the ENV
   handle is returned host-only (`SQL_SUCCESS`, no sidecar) with a classified
   `IM002`/`IM001` stored, a host-only DBC allocates under it, and the four
   connect entrypoints report the state on the DBC. Spawn, handshake, and
   `alloc_env` failures after a valid load keep the `SQL_ERROR` + stderr path,
   because there is no handle to carry them.
2. **No DSN-level override at environment allocation.** The DSN arrives with
   `SQLConnect`/`SQLDriverConnect`, after the sidecar is already running.
   `ODBC.INI\<DSN>` values are per-connection configuration applied at connect;
   ADR 0005 settles this as host-side, connection-level resolution
   (`docs/setup-dialog-plan.md` phase 3).

So this slice did driver-level `ODBCINST.INI` discovery; the SQLSTATE
diagnostics landed in a separate follow-up, and DSN overrides are implemented at
connect.

## Decisions

- **Value names:** PascalCase `REG_SZ` values, read from
  `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>` in the 64-bit view. The full
  set is in ADR 0007 decision 1a: `SidecarCommand`, `ProtocolType`,
  `TransportType`, `TransportEndpoint`, `TransportTls*`, `TransportTokenFile`,
  `IpcTimeoutMs`, `SetupSchema`, and `SetupProvider`.
- **Driver name:** a fixed constant `"flex-odbc"` (`sdk/src/config.rs`), matching
  what a setup DLL/installer registers. Documented in `BUILD.md`.
- **Scope:** `HKLM` only. No `HKCU`: `SidecarCommand` names an executable, and a
  user-writable value would be an execution path (issue #3 security note). The
  test/deployment override `FLEX_ODBC_ODBCINST_ROOT` (a path relative to
  `HKCU`) is the exception; production never sets it.
- **Source:** the driver key is the only source. `FLEX_ODBC_CONFIG` and both
  `driver.properties` files were removed by `5-config-registry-only`.
- **Missing value:** a present-but-incomplete key is `IM001`; a key with no
  connection values is `IM002`. There is no file fallback.
- **Errors:** discovery failures classify exhaustively as `IM002` (configuration
  absent: `NotFound`, or `Io` with `ErrorKind::NotFound`) or `IM001`
  (configuration present but unusable: every other `ConfigError` and an
  unsupported `ipc.mode`/`protocol.type`). They are stored on the host-only
  environment and reported by the four connect entrypoints on the DBC. Spawn and
  handshake failures after a valid load stay `SQL_ERROR` + a stderr message.

## Testability

The loader takes an injectable registry root so tests are hermetic: production
uses `HKLM`; tests set `FLEX_ODBC_ODBCINST_ROOT` to a temporary
`HKCU\SOFTWARE\FlexOdbcTests\<unique>` base, create the driver key there, and
delete it on drop. Tests must not require administrator rights. Cover:
registry-only resolution; the required/inapplicable value rules; the
`FLEX_ODBC_ODBCINST_ROOT` seam; missing values and keys; an invalid
`TransportType`; a non-string value; and the token-file-only rule.

## Files

- `sdk/src/config.rs` — discovery, precedence, value names, driver-name
  constant, injectable root.
- `sdk/src/platform.rs` — Win32 registry FFI (`platform::registry`): key
  open/read-string plus the test-only create/write/delete helpers.
- `sdk/src/error.rs` — any new config error variant (e.g. a registry read
  failure) if needed.
- `sdk/Cargo.toml` — `Win32_System_Registry` feature on `windows-sys`.
- `BUILD.md`, `DEVELOPMENT.md`, `docs/handoff.md` — document the registry
  layout, precedence, and the two deferrals.
- `.claude/rules/`? No rule change: this is config discovery, not ODBC wire
  behaviour.
- Tests: unit tests in `sdk/src/config.rs` against the injected root.

## Deferred (record in docs/deferred.md)

- **DSN-level `ODBC.INI` overrides.** Needs the sidecar spawn deferred to first
  connect, which changes the environment lifecycle (ADR 0001) — out of scope.
- **`IM002`/`IM001` SQLSTATE for a bad registry entry.** Resolved by
  `6-config-bad-driver-diagnostic` (fixture 04253c0 / implementation 2ddf137):
  see `docs/test-specs/phase-6/config-bad-driver-diagnostic.md`. DM observation
  stays open in `docs/deferred.md`.
- **Setup/installer DLL registration.** Separate follow-up; this slice only
  reads what such an installer would write.

## Out of scope

- A second transport or `ipc.mode` other than `pipe` (ADR 0002).
- The setup DLL, 32-bit registry views, or production `HKCU`.
