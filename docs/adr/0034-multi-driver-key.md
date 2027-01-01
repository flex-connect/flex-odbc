# 0034 — Per-connection driver-key resolution for multiple registered driver names

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/config.rs`, `sdk/src/odbc/connect.rs`
- **Date:** 2026-12-21
- **Deciders:** project owner (direction and sign-off), task architect (design)
- **Related:** ADR 0001 (sidecar per environment), ADR 0002 (per-environment
  serialization and cancellation), ADR 0005 (DSN setup dialog and driver
  identifier; §6 Default data source), ADR 0007 (gRPC transport; ODBCINST.INI
  driver key as the only configuration source), ADR 0008 (TLS/auth material),
  ADR 0009 (OAuth2), ADR 0012 (attribute pass-through), ADR 0014 (file DSNs),
  ADR 0017 (SQL normalization rules), ADR 0021 (sidecar launch; one process per
  driver key), ADR 0022 (SQL normalization seam; `SqlDialect`), ADR 0028 (hello
  capability advertisement), ADR 0031 (hello capability widening),
  `docs/test-specs/phase-10/multi-driver-key.md`,
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md`,
  `docs/test-specs/phase-6/connect-dsn-resolution.md`,
  `docs/test-specs/phase-4/sql-get-info.md`, `sdk/src/config.rs`,
  `sdk/src/odbc/handles/env.rs`, `sdk/src/odbc/handles/channel.rs`,
  `sdk/src/odbc/handles/connection.rs`, `sdk/src/odbc/connect.rs`,
  `sdk/src/odbc/ffi/connection.rs`, `sdk/src/odbc/ffi/env.rs`,
  `sdk/src/odbc/ffi/common.rs`, `sdk/src/odbc/ffi/cancel.rs`,
  `sdk/src/odbc/ffi/statement/`, `sdk/src/odbc/attributes.rs`,
  `sdk/src/odbc/functions.rs`, `sdk/src/odbc/handles/statement.rs`,
  `sdk/src/odbc/handles/registry.rs`, `sdk/src/odbc/setup_glue.rs`,
  `sdk/src/odbc/enumerate.rs`, `sdk/src/odbc/info.rs`,
  `sdk/src/setup_engine/registry.rs`, `sdk/src/launcher.rs`,
  `sdk/src/transport.rs`, `crates/flex-odbc-test-support/src/driver_config.rs`,
  `docs/developer/grpc-deployment.md`, `BUILD.md`
- **Amends:** ADR 0001 decision 1 (one sidecar process per environment becomes
  one sidecar session per (environment, driver key); a launched process is
  shared per driver key) and decision 5 (decision 5's single environment-wide
  resolved driver key becomes a per-connection driver key with the default
  session on `flex-odbc`); ADR 0002 (per-environment serialization becomes
  per-session serialization; cancellation stays out of band); ADR 0021 decision
  2 (a session is per environment becomes a session is per (environment, driver
  key); one launched process per driver key is unchanged) and decision 3 (idle
  stop unchanged, now across every session sharing the driver key); ADR 0028
  decision 5 (environment-scoped advertisement and overrides become per
  (environment, driver key) session; the default session's maps answer
  pre-connect host-owned `SQLGetInfo`); ADR 0022 (the driver-key `SqlDialect`
  default is per session; the connection-string/DSN override still wins); ADR
  0012 decision 3 (extension: pre-connect forwarded attributes are recorded and
  replayed on a non-default session); ADR 0008 decisions 2 and 3 (TLS/auth
  material is read once per session at session establishment: the default
  session at `SQLAllocHandle(ENV)`, a non-default session at its first
  connect); ADR 0031 (the hello capability widening applies per session); and
  the phase-6 frozen rule in
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md` (the stored default
  config failure is reported after the connection's driver key is resolved and
  only when that key is the default key). No accepted ADR decision is
  rewritten; the amendments are scoped to multiple registered driver names.
- **Wire impact:** none. No proto field, message, capability bit,
  `Request.body` entry, governed operation, `build.rs` classification, or
  `PROTOCOL_VERSION` bump. A non-default driver key is another
  `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect` sequence on its
  own channel; the existing frames are unchanged. An old sidecar serves a
  non-default key exactly as it serves the default key.
- **Grill:** required — [notes](grill-notes/0034-multi-driver-key-grill-notes.md)

## Context

### Today

- `DriverConfig::load()` (`sdk/src/config.rs:476`) is `load_for_driver(None)`,
  which resolves to the `flex-odbc` ODBCINST.INI subkey (`DRIVER_NAME`,
  `config.rs:40`). `Environment::establish_sidecar()`
  (`sdk/src/odbc/handles/env.rs:220-221`) calls it at
  `SQLAllocHandle(SQL_HANDLE_ENV)` and installs the resulting channel,
  `SqlGetInfo` overrides, hello advertisement, and `SqlDialect` normalizer on
  the environment (`env.rs:229-264`, `:291-342`). Every connection under that
  environment uses that one session: `SQLAllocHandle(SQL_HANDLE_DBC)` sends
  `alloc_connect` on it (`sdk/src/odbc/connect.rs:196-292`), and
  `SQLConnect`/`SQLDriverConnect` send `connect` on it (`connect.rs:303-407`,
  `:642-726`).
- The setup engine already resolves per identifier. `plan_connect`
  (`sdk/src/odbc/setup_glue.rs:47-191`) computes
  `identity = select_driver_identifier(explicit DRIVER, stored DSN Driver).unwrap_or("flex-odbc")`
  (`setup_glue.rs:99-103`), `load_setup_engine(identity)` calls
  `DriverConfig::load_for_driver(Some(identity))` (`setup_glue.rs:263`),
  `HostEnumerator::enumerate` loads
  `DriverConfig::load_for_driver(Some(&request.driver))` (`setup_glue.rs:388-389`),
  and `ConfigDSN` uses `lpszDriver`. `resolve_driver_key`
  (`config.rs:337-414`) already implements the identifier-to-subkey rules:
  blank/absent -> `flex-odbc`; a direct subkey name; a path-like identifier
  (contains `\` or `/`, or ends `.dll`) matches a subkey's `Driver` value
  case-insensitively; otherwise `flex-odbc`. The direct-subkey branch returns
  the caller's casing (`base.subkey(name)`), and `DriverConfig.driver_key` is
  the full display path (`HKLM\...\<subkey>`).
- `OdbcIni::resolve` (`sdk/src/setup_engine/registry.rs:210-221`) completes a
  `DSN=` connection string from ODBC.INI (user scope then system scope,
  `read_dsn` `:189-194`) and returns `None` when an explicit `DRIVER` is present
  (presence-based, even blank), no usable `DSN`, an unregistered DSN, or a
  registry error. `complete_connection_string`
  (`sdk/src/setup_engine/dsn.rs:28-63`) emits `DRIVER=<value>` when the
  application supplied `DRIVER=` or the DSN has a `Driver` value.
- `SQLGetInfo` (`sdk/src/odbc/info.rs:109-130`) evaluates
  `env.info_override(info_type).or_else(|| env.advertised_info(info_type)).or_else(|| host_value(info_type)).unwrap_or_else(default)`;
  `host_value(SQL_DRIVER_NAME)` is `"flex_odbc.dll"` (`info.rs:457`). The
  host-owned values are available on an allocated-but-never-connected DBC
  (`sdk/src/odbc/ffi/connection.rs:518-531`) for the Windows DM's pre-connect
  classification probe. The cursor values (`info.rs:161-167`) and
  `SQL_TXN_CAPABLE` (`info.rs:835`) read the environment's channel
  capabilities.
- `SQLSetConnectAttr`/`SQLGetConnectAttr` (`ffi/connection.rs:940`, `:1117`)
  forward every non-host-owned attribute to the sidecar through
  `request_attribute` (`sdk/src/odbc/ffi/common.rs:243`) using
  `dbc.connection_id()`, and work before connect.
- `SQLSetEnvAttr` (`sdk/src/odbc/ffi/env.rs:33-108`) sends
  `SQL_ATTR_ODBC_VERSION` as `set_env_attr` on the environment's channel when
  the environment is not host-only and no connection is allocated
  (`ffi/env.rs:61-81`), and stores the version on the environment
  (`env.set_odbc_version`).
- Capability reads today go through the environment's single channel:
  `SQLGetFunctions` uses `env.capabilities()` (`ffi/connection.rs:710-712`),
  `SQLNativeSql` raw mode (`ffi/connection.rs:1265`), `SQLGetInfo` cursor
  values and `SQL_TXN_CAPABLE`, statement/catalog gates, cancel, and connect.
- The environment's request-id counter is one shared `AtomicU64`
  (`env.rs:91`, `:407-408`); `reopen` loads `start` from it and stores `next`
  back (`env.rs:460-519`). `connection_connected`/`connection_disconnected`
  delegate to `self.channel` (`env.rs:753-760`); `dissolve` uses one
  `env_handshake_deadline()` (`env.rs:779-792`); `release_launcher` uses one
  `launcher_released: AtomicBool` (`env.rs:93`, `:794-802`).
- The launcher registry is keyed by the driver key (`LaunchKey` is the driver
  key only, `sdk/src/launcher.rs:35-38`); `register_channel`
  (`launcher.rs:1318-1340`) keeps a list of channels per key, and `release`
  (`launcher.rs:1387-1402`) re-arms the idle stop.
- `DriverConfigFixture` (`crates/flex-odbc-test-support/src/driver_config.rs`)
  creates only the `flex-odbc` subkey; `create_key` is private and `set`/
  `set_u32`/`set_property` write only under `self.key`. `sdk/abi-tests` has no
  `windows-sys` dependency.

### The gap

A second registered driver name — for example `flex-odbc-trino` — can have its
own ODBCINST.INI key with its own `TransportEndpoint`/launch values,
`SetupSchema`/`SetupProvider`, `SqlGetInfo.*` overrides, and `SqlDialect`. The
setup engine can configure a DSN for it, but a connection to that DSN or with
`DRIVER=flex-odbc-trino` still loads the `flex-odbc` key: the host always reads
`flex-odbc` at `SQLAllocHandle(ENV)`, before the connection string is known.
The second key's endpoint, overrides, and dialect are never used.

### Constraints

- The environment owns the sidecar channel and its `hello`/`alloc_env` session
  (`CLAUDE.md` architecture invariant; ADR 0001 decision 1).
  `SQLAllocHandle(ENV)` establishes it before any connection string exists.
  This is an existing host model deviation from the reference: the Driver
  Manager calls the driver's `SQLAllocHandle(ENV)` at first connect, while the
  host establishes the default session at `SQLAllocHandle(ENV)` (ADR 0001; the
  phase-10 spec's Conflicts/pending note). It is not presented as reference
  behavior.
- The driver name is only known at connect time: from the connection string's
  `DRIVER=` or the resolved DSN's `Driver=` (reference Driver Guidelines;
  `OdbcIni::resolve`).
- The default-key behavior must not change: existing DSNs and connection
  strings that name `flex-odbc`, name no driver, or name an unregistered driver
  keep the same wire sequence, the same pre-connect `SQLGetInfo` answers, the
  same config-failure diagnostics (phase-6 spec), and the same launch/idle
  behavior (ADR 0021).
- The wire protocol is unchanged (ADR 0007 decision 6: gRPC only; no new
  transport). A second driver key is another
  `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect` sequence on its
  own channel.
- The reference: `SQLDriverConnect` Driver Guidelines — "If the connection
  string contains the **DRIVER** keyword, the driver cannot retrieve information
  about the data source from the system information. If the connection string
  contains the **DSN** keyword or does not contain either the **DSN** or the
  **DRIVER** keyword, the driver can retrieve information about the data source
  from the system information"; the **DRIVER** keyword is "Description of the
  driver as returned by the **SQLDrivers** function" (the ODBCINST.INI subkey
  name; the host's DLL-path match is a compatibility extension for direct
  callers, not a DM behavior); `SQLConnect` Driver Manager Guidelines — the
  Driver Manager locates the data source specification and connects to the
  associated driver, and "After it is connected to by the Driver Manager, a
  driver can locate its corresponding data source specification in the system
  information and use driver-specific information from the specification to
  complete its set of required connection information"; `SQLGetInfo` is
  connection-scoped and `SQL_DRIVER_NAME` is "A character string with the file
  name of the driver used to access the data source"; `SQLSetConnectAttr`/
  `SQLGetConnectAttr` work before connect, and the reference says a pre-connect
  attribute persists even if `SQLSetConnectAttr` fails in the driver when the
  application connects (the DM returns `SQL_SUCCESS_WITH_INFO`/`IM006` for the
  connection function); Appendix A: `IM001` "Driver does not support this
  function", `IM002` "Data source name not found and no default driver
  specified" (both are DM SQLSTATEs; the host's mappings are phase-6 frozen
  host choices).
- The Default data source fallback is DM-owned (ADR 0005 §6); FILEDSN
  resolution is DM-owned (ADR 0014). The host does not resolve file DSNs and
  has no driver-side Default fallback.
- Immediate pre-connect forwarding of `SQLSetConnectAttr` is the existing
  direct-FFI host behavior; the reference's DM defers the driver's
  `SQLSetConnectAttr` to connect.
- Existing ADRs: 0001 (one sidecar per environment; all connections under one
  environment share one process; per-environment serialization), 0007
  (ODBCINST.INI driver key is the only configuration source; values table),
  0021 (one launched process per driver key; a session is per environment;
  idle stop), 0028 (hello advertisement environment-scoped; overrides installed
  at ENV allocation), 0022 (`SqlDialect` driver-key default and environment
  default `Normalizer`), 0017 (normalization rules), 0012 (attribute
  pass-through), 0005 (setup engine per identifier), 0008 (TLS material read
  once at ENV allocation), 0009 (OAuth2), 0014 (file DSNs), 0031 (hello
  capability widening).

## Decision

### 1. The connection's driver identifier is resolved at connect from the connection string or its DSN

One shared resolution function in `sdk/src/config.rs` is used by the setup
engine and the connect path. It takes the explicit `DRIVER=` value (if any) and
the resolved DSN's `Driver=` value (if any), and returns the driver key.

- `SQLDriverConnect`/`SQLDriverConnectW`: the connection string's explicit
  `DRIVER=` value (presence-based, ASCII case-insensitive; a blank `DRIVER=`
  counts as absent for the identifier but still suppresses the DSN lookup per
  the reference Driver Guidelines and `OdbcIni::resolve`); otherwise the `DSN=`
  entry's `Driver=` value from ODBC.INI (user scope then system scope, as
  `OdbcIni::read_dsn`); otherwise none.
- `SQLConnect`/`SQLConnectW`: the `DSN=` entry's `Driver=` value (the host
  builds `DSN=<server>;UID=...;PWD=...` and resolves the DSN); otherwise none.
- A prompted `SQLDriverConnect` uses the identity the setup engine already
  selected (`select_driver_identifier(explicit DRIVER, stored DSN Driver)` with
  `flex-odbc` fallback). The completed connection string carries
  `DRIVER=<identity>` when the DSN has a `Driver` value or the application
  supplied `DRIVER=`, so the connect path resolves the same key from the
  completed string; when neither supplies a driver, the identity is `flex-odbc`
  and the completed string carries no `DRIVER=`, which resolves to `flex-odbc`.
- An unparseable connection string, a missing/unregistered DSN, a DSN without a
  `Driver` value, a DSN registry read error (as `OdbcIni::resolve` treats a
  registry read error as absent), or a `FILEDSN=`-only string (the host does not
  resolve file DSNs; ADR 0014) yields no identifier. `SQLConnect` with
  `ServerName="DEFAULT"` is an ordinary DSN name (`Default` section) with no
  driver-side Default fallback.
- The identifier resolves to an ODBCINST.INI subkey through the existing
  `resolve_driver_key` rules: blank/absent -> `flex-odbc`; a direct subkey name
  (driver description or DLL path); a path-like identifier (contains `\` or `/`,
  or ends `.dll` case-insensitively) matches the first subkey (sorted by
  ASCII-lowercased name) whose `Driver` value equals the identifier after
  `/` -> `\` normalization and trimming, compared ASCII case-insensitively;
  otherwise the `flex-odbc` fallback. The resolved subkey name is the
  connection's **driver key**.
- The driver key is the **canonical** registry subkey name: the host enumerates
  the base subkeys and matches case-insensitively to obtain the registry's
  actual casing, so `DRIVER=FLEX-ODBC-ALT` and `DRIVER=flex-odbc-alt` map to one
  session and one launch key.
- A load-by-resolved-location function in `sdk/src/config.rs` reads the subkey
  directly from the resolved location without re-running `resolve_driver_key`.
  The session map is keyed by the canonical resolved location path; the launcher
  key remains the resolved `DriverConfig.driver_key` (the full display path).
  The resolved path is never passed back through
  `load_for_driver(Some(...))`, which would re-resolve it and fall back to
  `flex-odbc`.
- The host reads a driver key's configuration once per (environment, driver
  key) session, not once per connection. The default key's configuration is
  snapshotted at `SQLAllocHandle(ENV)`; a non-default key's configuration is
  snapshotted at its first session establishment (the first connect that
  resolves to it). A later registry edit affects only a later environment for
  the default key and only a later session establishment for a non-default key.

### 2. The environment keeps one sidecar session per (environment, driver key)

The default `flex-odbc` session is established at `SQLAllocHandle(ENV)` exactly
as today: load the `flex-odbc` key, install its `SqlGetInfo` overrides and
`SqlDialect`, build the gRPC plan, connect/launch, run `hello`/`alloc_env`,
install the channel and hello advertisement. A discovery failure stores
`IM002`/`IM001` on the environment and leaves it host-only; a launch failure
fails allocation; a transport/handshake failure stores `08001`/`HY000` and
leaves it host-only (unchanged). A default-key launch failure still fails
`SQLAllocHandle(ENV)` as today (no handle, so no connection of any key); a
default-key discovery/config-defect/transport/handshake failure leaves the
environment host-only and does not block a non-default key connection.

A **session** owns everything that is per-driver-key today: the `Channel`
(sidecar, plan, launch key, idle close, reopen), the `SqlGetInfo` overrides, the
hello advertisement, the default `SqlDialect` normalizer, the stored config
failure, the `alloc_env` session, the request-id counter, and the launcher
release flag. The environment keeps the shared state: ODBC version, the
connections set, diagnostics, and the OAuth2 seams.

At connect, the host resolves the connection's driver key (decision 1):

- The default key uses the default session (no change).
- Another key gets or establishes that key's session on the environment: reuse
  an open or idle-closed session (an idle-closed channel reopens with its
  retained plan, as today); otherwise load the key's configuration and
  establish it with the same rules as the default session. After `alloc_env`
  and before `alloc_connect`/`connect`, the new session sends `set_env_attr`
  with the environment's stored ODBC version (when one was set), so the sidecar
  sees the same environment attribute as the default session.
- A discovery failure (`IM002`/`IM001`), a config-defect/transport/handshake
  failure (`08001`/`HY000`), or a launch failure (`08001`) is reported on the
  connecting DBC, not on the environment handle (the environment handle already
  exists). A failed session establishment is not cached, so a later connect
  retries.
- A key that exists but has no connection values (setup-only) is treated as
  absent for connection configuration and reports `IM002` (existing
  `ConfigError::NotFound` classification); a key with connection values that
  are unusable reports `IM001`.
- The session's hello advertisement, `SqlGetInfo` overrides, and `SqlDialect`
  apply to connections bound to it. TLS/auth material is read once per session
  at session establishment (ADR 0008 decisions 2 and 3): the default session at
  `SQLAllocHandle(ENV)`, a non-default session at its first connect; no
  reload/rotation within a session.

Per-environment serialization (ADR 0002) becomes per-session serialization: one
data request outstanding per session/channel; different sessions may run
concurrently. Cancellation stays out of band and targets the session of the
connection it names. The request-id counter is per session (or uses `fetch_max`
and never stores a lower value), so a reopen of one session cannot move the
counter backwards and duplicate an in-flight request id on another session.

The launcher registry stays keyed by driver key (ADR 0021 decision 2); each
session registers its channel under its own launch key, and the registry
already keeps a list of channels per key (`launcher.rs:1318-1340`).
`connection_connected`/`connection_disconnected` route to the bound session's
channel and launcher key, so a non-default connection's idle-stop count applies
to the non-default key's launcher entry. Environment free/drop releases every
session's launch key: the release flag is per session (or a set of released
keys), and `release_launcher` iterates every session and releases each
session's launch key once. `SQLFreeHandle(ENV)` sends `free_env` on every open
session and closes every channel; each session gets its own
`env_handshake_deadline()` for its best-effort `free_env`, and a failed or
timed-out `free_env` on one session does not block closing the others; an
idle-closed session sends nothing; freeing an environment with live connections
remains `HY010`.

Two idle mechanisms stay distinct: the process idle stop (ADR 0021 decision 3)
stops a launched process when no connection under any environment sharing that
driver key is connected for `SidecarIdleTimeoutMs`; the per-channel idle close
(ADR 0007 decision 5) closes a session's channel when no connection bound to
that session is connected and no request is in flight for
`TransportIdleTimeoutMs`.

This amends ADR 0001 decisions 1 and 5, ADR 0002, ADR 0021 decisions 2 and 3,
ADR 0028 decision 5, ADR 0008 decisions 2 and 3, and ADR 0031
(environment-scoped -> per (environment, driver key) session).

### 3. Connection binding and pre-connect attribute replay

`SQLAllocHandle(DBC)` is unchanged: it sends `alloc_connect` on the default
`flex-odbc` session (or allocates a host-only DBC with connection id 0 when the
default session is host-only) and binds the DBC to the default session.

At connect, after resolving the driver key:

- The default key keeps the DBC on the default session and its existing
  connection id.
- Another key establishes/reuses that key's session and sends `alloc_connect`
  on it (bounded by the login deadline). If `alloc_connect` fails, the connect
  fails with the mapped SQLSTATE and the DBC stays bound to its previous
  session (unconnected), so a later connect can retry.
- On a successful `alloc_connect`, the host binds the DBC to the resolved
  session and its new connection id, releases the old connection object with a
  best-effort `free_connect` notice (only when the old session is open and the
  old connection id is non-zero; a host-only default session sends nothing),
  clears `DbmsCache`, and replays the recorded pre-connect sets in order on the
  new connection object after `alloc_connect` and before `connect`.
- A replay rejection or a `connect` failure leaves the DBC bound to the
  resolved session (unconnected); the default connection object was already
  released. A later connect to the default key rebinds: it sends `alloc_connect`
  on the default session, releases the non-default connection object with
  `free_connect`, binds, and replays.
- `SQLDisconnect` leaves the DBC bound to its session and connection id; a
  reconnect to the same key reuses it, and a reconnect to another key rebinds as
  above.
- Every request that embeds a connection id uses the bound session's channel
  and the bound connection id. A reopen of a session re-allocates the
  server-side connection only for the DBCs bound to that session.

Pre-connect forwarded attributes:

- `SQLSetConnectAttr`/`SQLSetConnectAttrW` before connect continue to forward
  immediately to the default session (preserving the immediate verdict and
  pre-connect `SQLGetConnectAttr` read-back).
- The host records each successful forwarded set (attribute id and value) made
  while the DBC is not connected. Post-connect sets are not recorded (they are
  connection state on the bound session). The record is cleared on
  `SQLFreeHandle(DBC)`.
- When connect binds the DBC to a non-default session, the host replays the
  recorded sets in order on the new connection object after `alloc_connect` and
  before `connect`; a replay rejection fails the connect with the reply's
  SQLSTATE. This is a documented host deviation from the reference: the
  reference says a pre-connect attribute persists even if `SQLSetConnectAttr`
  fails in the driver when the application connects, and the DM returns
  `SQL_SUCCESS_WITH_INFO`/`IM006` for the connection function; the host treats
  a replay rejection on the resolved session as a connect failure with the
  reply's SQLSTATE (the default-key path is unchanged; the phase-10 spec's
  Conflicts/pending records it).
- Host-owned attributes and the deadline mirror are already per-DBC and need no
  replay. After connect, sets and gets go to the bound session.
- A pre-connect forwarded set on a host-only default session fails with the
  existing `request_attribute` mapping (no sidecar; `IpcError::Closed` -> the
  existing transport SQLSTATE), is not recorded, and is not replayed; the
  application can set it after connecting to the non-default key. No new
  local-record path is added.

`SQLDisconnect` and `SQLFreeHandle(DBC)` operate on the bound session as today;
a DBC that never connected stays bound to the default session.

### 4. Per-connection configuration scope

After connect, the connection's driver key determines:

- the sidecar endpoint/launch/TLS/auth material (the session's plan);
- the `SqlGetInfo` overrides and hello advertisement used by `SQLGetInfo` (the
  bound session's maps);
- the default `SqlDialect` normalizer (the bound session's `SqlDialect`), with
  the connection-string/DSN `SqlDialect` override still winning over the
  driver-key default and `tsql` as the final fallback;
- the setup schema/provider (already per identifier).

Every capability read resolves through the connection's bound session, not the
environment's default channel: `capabilities()`, `auth_capabilities()`,
`supports_raw_sql()`, `unimplemented_functions()`, `sidecar_handle()`,
`SQLGetInfo` cursor values and `SQL_TXN_CAPABLE`, `SQLGetFunctions`,
`SQLNativeSql` raw mode, statement/catalog gates, cancel, and connect.

Before connect (allocated-but-never-connected DBC), host-owned `SQLGetInfo`
values use the default session's overrides and advertisement, as today; the
Windows DM's pre-connect probe is unchanged. A non-default key's
`SqlGetInfo.SQL_DRIVER_ODBC_VER` override is not visible to the DM's pre-connect
classification (the DM classifies the driver DLL, which is the same
`flex_odbc.dll` for every key). After a later disconnect, the connection keeps
its bound session's configuration for the `08003` rule (host-owned values are
`08003` after disconnect except `SQL_ODBC_VER`, unchanged).

`SQL_DRIVER_NAME` stays `"flex_odbc.dll"`: the reference defines it as the file
name of the driver used to access the data source, and every registered driver
name is the same `flex_odbc.dll` host; it is not the ODBCINST.INI key name. A
driver key that wants a different reported name uses the existing
`SqlGetInfo.SQL_DRIVER_NAME` override. `SQL_DRIVER_VER` and
`SQL_DRIVER_ODBC_VER` are unchanged.

`SQLGetInfo` forwarded values (`SQL_DBMS_NAME`, `SQL_DBMS_VER`) and
`SQL_TXN_CAPABLE` come from the bound session's sidecar; the per-connection
`DbmsCache` is cleared on disconnect and on a session rebind. `SQLGetInfo`
precedence remains
`override -> advertisement -> host built-in -> default`, evaluated against the
bound session's maps.

### 5. Compatibility and fallback

- Existing DSNs and connection strings that name `flex-odbc`, name no driver,
  or name an unregistered driver behave exactly as today: the identifier
  resolves to the `flex-odbc` key (or the fallback), the default session is
  used, and no new wire frame is sent.
- A blank `DRIVER=` suppresses the DSN lookup and resolves to the `flex-odbc`
  fallback; it does not read the DSN's `Driver=`.
- An explicit `DRIVER=` wins over the DSN's `Driver=` when both appear. The
  host follows the phase-6 §G presence-based rule: an explicit `DRIVER=`, even
  blank, suppresses the DSN lookup regardless of keyword order; the explicit
  value wins when non-blank, and the `flex-odbc` fallback applies when blank.
  Repeated keywords use the first occurrence.
- An unregistered identifier (description or path) resolves to the `flex-odbc`
  fallback (existing `resolve_driver_key` rule); there is no "missing second
  key" path. The `flex-odbc` fallback is a host compatibility choice for
  direct-FFI callers (existing rule and `BUILD.md`), not the reference DM's
  `IM003`; the DM would return `IM003` for an unregistered `DRIVER` keyword.
- The Default data source fallback is DM-owned (ADR 0005 §6); the host's
  `flex-odbc` fallback for a missing/unregistered DSN is a direct-FFI
  deviation. `DSN=DEFAULT` is an ordinary DSN name (`Default` section) with no
  driver-side Default fallback.
- FILEDSN resolution is DM-owned (ADR 0014); the host does not resolve file
  DSNs, so a `FILEDSN=`-only string yields no identifier and falls back to
  `flex-odbc` (direct-FFI deviation).
- A registered driver key that is present but unusable (missing `ProtocolType`,
  non-string required value, bad endpoint, missing TLS material, etc.) reports
  its own `IM001`; a missing key reports `IM002`; a key that exists but has no
  connection values (setup-only) is treated as absent for connection
  configuration and reports `IM002` (existing `ConfigError::NotFound`
  classification); a transport/handshake failure reports `08001`/`HY000`.
  `IM001`/`IM002` are the phase-6 frozen host mappings (present-but-unusable vs
  absent config) and `08001`/`HY000` are the ADR 0001 §4 / ADR 0007
  transport/handshake mappings; they are host-chosen mappings, not the
  reference's definitions of `IM001`/`IM002` (which are DM SQLSTATEs). These are
  reported on the connecting DBC, not on the environment handle, when the key
  is non-default.
- A missing or unusable default `flex-odbc` key does not block a connection
  that resolves to another registered key: the connect path resolves the
  connection's driver key before consulting the default session's stored config
  failure; the stored default failure applies only when the connection resolves
  to the default key. This amends the phase-6 frozen rule
  (`docs/test-specs/phase-6/config-bad-driver-diagnostic.md`) "the four connect
  entrypoints report the stored SQLSTATE before DSN resolution or any request":
  the host resolves the connection's driver key first (which may read ODBC.INI
  for a `DSN=`), and reports the stored default failure when the resolved key
  is the default key; no sidecar request is sent on the default session. The
  observable behavior for a DBC whose connection resolves to the default key is
  unchanged (same SQLSTATE, no sidecar request).
- The amended order: resolve the connection's driver key first; if the resolved
  key is the default key, report the stored default config failure before the
  already-open `08002` and empty-input checks, exactly as the phase-6 rule
  requires (an empty connection string and an empty `SQLConnect` `ServerName`
  resolve to the default key, so a config-failed default environment reports
  the stored failure for them — unchanged); if the resolved key is non-default,
  skip the stored default failure and proceed. The already-open `08002` check
  applies to every connect. `SQLConnect`/`SQLConnectW`'s
  `report_config_failure` and `plan_connect`'s `connect_precheck_error` move
  after driver-key resolution (or take the resolved key), so a host-only
  default environment with a valid second key can connect via
  `SQLDriverConnect` and the Test button.
- No wire protocol change: the same requests and responses; a session is
  another `hello`/`alloc_env`/`set_env_attr`/`alloc_connect`/`connect` sequence
  on its own channel; no proto field, capability bit, or envelope change.

### 6. Setup engine and enumeration probe

- `ConfigDSN`/`ConfigDSNW` keep using `lpszDriver`.
- The connect prompt keeps using `select_driver_identifier(explicit DRIVER,
  stored DSN Driver)` with `flex-odbc` fallback.
- The Test button's `test_connection_string` includes `DRIVER=<request.driver>`
  (`setup_glue.rs:407`) so the connect path resolves the same key.
- The enumeration probe (`HostEnumerator`/`enumerate.rs`) binds its transient
  environment/connection to the driver key it loaded (`request.driver`), not
  the default: the probe must pass the driver identity explicitly or include
  `DRIVER=<request.driver>` in the probe's connection string so its transient
  connection uses the loaded key's session rather than the default.
- The setup schema/provider remain per identifier (`load_setup_engine`,
  `setup_glue.rs:263`).

### 7. Tests and documentation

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

## Alternatives considered

- **Re-establish the environment's single channel at connect for the resolved
  key.** Rejected: it breaks mixed connections under one environment (a second
  connection to another key would tear down the first connection's sidecar),
  and it would make the environment's overrides, advertisement, and dialect
  flip under live connections.
- **Defer all sidecar establishment to connect (host-only ENV until connect).**
  Rejected: it changes the phase-6 frozen config-failure rule, the DM's
  pre-connect classification, the `SQLAllocHandle(ENV)` failure semantics
  (launch/TLS/handshake), and the existing `alloc_connect` wire sequence; it
  also breaks the existing tests that expect ENV allocation to establish the
  sidecar.
- **One sidecar session per (environment, driver key), default established at
  ENV allocation.** Chosen.
- **Resolve the driver key from the DLL path only.** Rejected: the reference's
  `DRIVER` is the driver description returned by `SQLDrivers`; the host already
  supports both a description and a DLL path (`resolve_driver_key`), and DSNs
  carry `Driver=` as the description or path. The DM passes `DRIVER=<description>`
  or the DLL path; both resolve.
- **Pass the resolved registry path back to
  `DriverConfig::load_for_driver(Some(key))`.** Rejected: `resolve_driver_key`
  would re-resolve the full path and fall back to `flex-odbc`; a
  load-by-resolved-location function is required.
- **Make `SQL_DRIVER_NAME` report the registered driver key name.** Rejected:
  the reference defines it as the file name of the driver; the host DLL is
  `flex_odbc.dll` for every registered name; a key can override it with
  `SqlGetInfo.SQL_DRIVER_NAME`.
- **Replay pre-connect attributes by deferring all pre-connect forwarding until
  connect.** Rejected: it changes the immediate verdict and pre-connect
  read-back of `SQLSetConnectAttr`/`SQLGetConnectAttr`; recording and replaying
  on a non-default session preserves existing behavior.
- **Write the second key directly in `sdk/abi-tests/tests/common/mod.rs`.**
  Rejected: `sdk/abi-tests` has no `windows-sys` dependency; the fixture
  extension is the supported path.

## Consequences

- Positive: multiple registered driver names each get their own
  endpoint/launch/setup/overrides/dialect; mixed connections under one
  environment; existing DSNs unchanged; no wire change.
- Negative: the environment gains a session map and per-session state;
  `Connection` gains a session binding; pre-connect forwarded attributes are
  recorded and replayed; the phase-6 config-failure rule is amended for
  non-default keys; `SQLFreeHandle(ENV)`/drop must release every session's
  launcher entry; the launcher registry's per-key channel registration must
  handle multiple channels per environment (one per key); every capability read
  must route through the bound session.
- Compatibility: default-key behavior is byte-for-byte the same wire sequence;
  non-default keys are new.
- Docs: `grpc-deployment.md`, `BUILD.md`, the phase-10 spec; the phase-6 spec's
  config-failure order is amended by this ADR and updated in the implementation
  task.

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

## References

- Microsoft ODBC Programmer's Reference: `SQLConnect`, `SQLDriverConnect`,
  `SQLGetInfo`, `SQLAllocHandle`, `SQLSetConnectAttr`, `SQLGetConnectAttr`,
  Appendix A ODBC error codes (digest in
  `docs/test-specs/phase-10/multi-driver-key.md`).
- ADR 0001 — one sidecar per environment; ADR 0002 — per-environment
  serialization and cancellation; ADR 0005 — DSN setup dialog and driver
  identifier; ADR 0007 — gRPC transport and the ODBCINST.INI driver key; ADR
  0008 — TLS/auth material; ADR 0009 — OAuth2; ADR 0012 — attribute
  pass-through; ADR 0014 — file DSNs; ADR 0017 — SQL normalization rules; ADR
  0021 — sidecar launch; ADR 0022 — SQL normalization seam and `SqlDialect`;
  ADR 0028 — hello capability advertisement; ADR 0031 — hello capability
  widening.
- `docs/test-specs/phase-10/multi-driver-key.md`,
  `docs/test-specs/phase-6/config-bad-driver-diagnostic.md`,
  `docs/test-specs/phase-6/connect-dsn-resolution.md`,
  `docs/test-specs/phase-4/sql-get-info.md`,
  `docs/developer/grpc-deployment.md`, `BUILD.md`.
