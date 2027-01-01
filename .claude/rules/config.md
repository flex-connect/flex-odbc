---
paths:
  - "sdk/src/config.rs"
  - "sdk/src/transport.rs"
  - "sdk/src/sidecar.rs"
  - "sdk/src/launcher.rs"
  - "sdk/src/odbc/enumerate.rs"
  - "sdk/src/odbc/setup_glue.rs"
  - "sdk/src/setup_engine/**"
  - "sdk/src/setup_engine/**/*"
  - "sdk/src/ipc/**"
  - "sdk/src/ipc/**/*"
  - "docs/test-specs/phase-6/**"
  - "docs/test-specs/phase-6/**/*"
  - "docs/test-specs/phase-7/**"
  - "docs/test-specs/phase-7/**/*"
---

## Configuration and lifecycle

- Discovery: the resolved `HKLM\SOFTWARE\ODBC\ODBCINST.INI\<driver>` key is the
  only source. `HKLM` only, never `HKCU`: a user-writable driver key would be
  an execution path (issue #3). There is no `driver.properties` and no
  `FLEX_ODBC_CONFIG`. A test/deployment override, `FLEX_ODBC_ODBCINST_ROOT`,
  names a registry path
  relative to `HKCU`; production never sets it. The process CWD is never
  searched.
- Discovery yields a TLS gRPC client configuration: `ProtocolType=protobuf`
  (case-insensitive) and `TransportEndpoint=https://host[:port]` are required,
  with optional `TransportTls*` material and `TransportTokenFile` (the only
  token source). Server trust comes from the Windows system store. Stale
  pipe-era values, including `TransportType`, `SidecarCommand`, `IpcMode`, and
  `IpcTimeoutMs`, are ignored. A missing or unusable configuration allocates a
  host-only environment reporting `IM002`/`IM001` (ADR 0007; see also ADR 0002
  §7).
- `SQLAllocHandle(ENV)` opens the channel and runs `hello`/`alloc_env`.
  `SQLDisconnect` leaves the channel up. `SQLFreeHandle(DBC)` sends
  `free_connect`. `SQLFreeHandle(ENV)` sends `free_env` and closes the channel.
- Follow-ups: Linux/unixODBC (#4) and async execution (out of scope).
