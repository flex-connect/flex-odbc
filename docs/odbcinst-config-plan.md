# ODBCINST.INI configuration — scope (issue #3)

Status: in progress (2026-12-05). Contract: issue #3 and this file.

## Architecture constraint (read first)

The driver resolves its configuration during `SQLAllocHandle(SQL_HANDLE_ENV)`,
because that call spawns the sidecar (`sdk/src/odbc/ffi/env.rs::alloc_env`).
Two consequences bound this slice:

1. **No SQLSTATE for a config failure.** Environment allocation has no returned
   handle to carry a diagnostic (the documented behaviour is `SQL_ERROR` plus a
   stderr message, `allocation.rs`). A stable `IM002`/`IM001` needs a DBC or
   statement handle, which does not exist yet.
2. **No DSN-level override.** The DSN arrives with `SQLConnect`/
   `SQLDriverConnect`, after the sidecar is already running. Honouring
   `ODBC.INI\<DSN>` would require deferring the spawn to first connect — an
   ADR 0001/0002 spine change, not a config change.

So this slice does **driver-level** `ODBCINST.INI` discovery only. DSN overrides
and SQLSTATE diagnostics are deferred (see "Deferred" below); both would need a
separate architectural change.

## Decisions

- **Value names:** `SidecarCommand`, `ProtocolType`, `IpcMode` (PascalCase), read
  from `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<DriverName>` in the 64-bit view.
- **Driver name:** a fixed constant `"flex-odbc"` (`sdk/src/config.rs`), matching
  what a setup DLL/installer registers. Documented in `BUILD.md`.
- **Scope:** `HKLM` only. No `HKCU`: `SidecarCommand` names an executable, and a
  user-writable value would be an execution path (issue #3 security note).
- **Precedence** (highest first):
  1. `FLEX_ODBC_CONFIG` — dev/test override; strict when set (unchanged).
  2. `ODBCINST.INI\<DriverName>` registry values.
  3. `<dll>\config\driver.properties`, then `<dll>\driver.properties`
     (back-compat, unchanged).
- **Partial registry entry:** if the driver key exists but is missing a required
  value, fall through to `driver.properties` for that value rather than failing;
  if neither source supplies it, allocation fails with the existing missing-
  property error on stderr.
- **Errors:** keep `SQL_ERROR` + a stderr message naming the source and the
  missing/invalid value. No SQLSTATE (no handle).

## Testability

The loader takes an injectable registry root so tests are hermetic: production
uses `HKLM`, tests create a temporary key under
`HKCU\SOFTWARE\FlexOdbcTests\<unique>` and point the loader at it. Tests must not
require administrator rights, and must clean up the key. Cover: registry-only
resolution; precedence over `driver.properties`; `FLEX_ODBC_CONFIG` strictness
unchanged; a missing value falling through; an invalid `protocol.type`/`ipc.mode`
still rejected.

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
- **`IM002`/`IM001` SQLSTATE for a bad registry entry.** Needs a handle; the
  current `SQLAllocHandle(ENV)` contract is `SQL_ERROR` + stderr.
- **Setup/installer DLL registration.** Separate follow-up; this slice only
  reads what such an installer would write.

## Out of scope

- A second transport or `ipc.mode` other than `pipe` (ADR 0002).
- Changing the config file search order or `FLEX_ODBC_CONFIG` semantics.
- The setup DLL, 32-bit registry views, or `HKCU`.
