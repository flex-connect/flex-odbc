# 0024 — Sidecar client seam and explicit handle parents

- **Status:** Proposed
- **Implementation:** implemented — `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/`
- **Date:** 2026-12-18
- **Deciders:** project owner (direction), task architect (design)
- **Related:** ADR 0002 (per-environment serialization and cancel), ADR 0003 (ODBC object model, decision 1), ADR 0007 (gRPC transport), ADR 0008 (gRPC auth), ADR 0009 (data-source auth), ADR 0010 (scroll fetch), ADR 0011 (integrated auth), ADR 0012 (attribute pass-through), ADR 0015 (sample implementations and conformance tiers), ADR 0018 (sample connection seam), ADR 0019 (schema enumeration), ADR 0021 (sidecar launch), ADR 0023 (server SDK router), `docs/architecture/agreed-findings.md` G8-12 / S6 and G8-30, `sdk/src/sidecar.rs`, `sdk/src/odbc/handles/`, `sdk/src/odbc/ffi/`, `test-harness`, `docs/deferred/open.md`
- **Amends:** ADR 0003 decision 1 (children hold explicit parent references instead of parent tokens; the registry keeps identity and the handle table; parent-child tracking and `HY010` are unchanged). ADR 0007, ADR 0018, ADR 0021, and ADR 0023 are unchanged.
- **Wire impact:** none. No proto field, no capability bit, no `PROTOCOL_VERSION` bump. The `Request`/`Response` envelope, the gRPC transport, and the sidecar protocol are unchanged.
- **Grill:** required — [notes](grill-notes/0024-sidecar-client-seam-grill-notes.md)

## Context

The ODBC domain depends on the concrete `Sidecar` type and on a process-global
handle registry (G8-12 / S6). Both dependencies are verified in the current
tree.

### Concrete `Sidecar` dependency

- `sdk/src/sidecar.rs:65` `pub struct Sidecar` holds `session: Arc<Session>`
  (`:68`), `transport: TransportRuntime` (`:70`), the capability `AtomicBool`s
  (`:72-99`: `supports_auth_material`, `supports_auth_config`,
  `supports_integrated_auth`, `supports_certificate_auth`,
  `supports_auth_refresh`, `supports_static_cursor`, `supports_bookmarks`,
  `supports_output_parameters`, `supports_set_pos`, `supports_enumeration`,
  `supports_wide_decimal`), `unimplemented_functions: Mutex<Vec<String>>`
  (`:101`), and `deferred: Mutex<VecDeque<Request>>` (`:104`).
- `Sidecar::connect_grpc` (`:137`) builds the `Session` and calls
  `TransportRuntime::connect`; `#[cfg(test)] connect_grpc_plaintext` (`:148`);
  `from_parts` (`:154`); capability getters/setters (`:189-306`); `request`
  (`:316`), `request_until` (`:328`), `request_internal` (`:461`), `notify`
  (`:482`), `cancel` (`:586`), `shutdown` (`:657`), `env_handshake_deadline`
  (`:739`), `run_handshake` (`:797`).
- `TransportRuntime` (`:914`) holds `abort: Box<dyn SessionAbort>`, `writer`,
  `reader`, and `writer_thread`; `TransportRuntime::connect` (`:950`)
  hard-codes `crate::ipc::grpc::GrpcTransport::connect(plan)?` at `:954`;
  `connect_plaintext` (`:960`); `start(transport: Box<dyn SessionTransport>,
  session)` (`:967`) already accepts the `SessionTransport` trait;
  `from_parts` (`:1086`).
- `sdk/src/odbc/handles/env.rs:732` `connect_plan` hard-codes
  `launcher::acquire(plan)` (`:734`) and `Sidecar::connect_grpc(plan)` (`:736`);
  it is called from `establish_sidecar` (`:143`, call `:169`), `reopen` (`:387`,
  call `:396`), and `enumerate.rs:124`.
- `Environment` (`:39`) owns `channel: Arc<Channel>` (`:44`),
  `connections: Mutex<HashSet<usize>>` (`:42`), `config_failure` (`:47`),
  `info_overrides` (`:51`), `next_request_id` (`:53`), and
  `launcher_released` (`:55`); `install_sidecar` (`:226`), `has_sidecar`
  (`:241`), `sidecar_handle` (`:246`), capability getters (`:270-332`),
  `acquire` (`:370`), `ensure_sidecar` (`:381`), `reopen` (`:387`),
  `restore_connections` (`:444`), `request` (`:493`),
  `request_with_connection` (`:510`), `request_with_connection_then` (`:527`),
  `notify` (`:575`), `request_with_refresh` (`:602`), `cancel` (`:639`),
  `dissolve` (`:675`).
- `Channel` (`sdk/src/odbc/handles/channel.rs:94`) holds
  `data: Mutex<ChannelData>` (`:95`), `changed: Condvar` (`:96`), and
  `thread: Mutex<Option<JoinHandle<()>>>` (`:97`); `ChannelState` (`:61`),
  `Reopen` (`:26`), `Reservation` (`:36`), `Active` (`:50`); `install`
  (`:139`), `reserve_notice` (`:162`), `reserve` (`:179`),
  `begin_reopen_until` (`:242`), `finish_reopen` (`:310`),
  `finish_acquired` (`:334`), `launch_key` (`:387`), `sidecar` (`:461`),
  `stop_and_take` (`:472`). Every one of these stores or returns
  `Arc<Sidecar>`.
- `sdk/src/launcher.rs`: `LaunchKey` (`:37`), `acquire` (`:403`),
  `Establishing` (`:448`), `establishing` (`:474`), `register_channel`
  (`:769`), `connection_opened` (`:794`), `connection_closed` (`:805`),
  `request_completed` (`:822`), `release` (`:838`).
- `sdk/src/transport.rs`: `GrpcClientPlan` (`:354`), `LaunchPlan` (`:403`),
  `for_launch_dial` (`:386`), `build_grpc_client_plan` (`:422`).
- `sdk/src/ipc/mod.rs`: `PROTOCOL_VERSION` (`:67`), `SessionTransport`
  (`:73`), `SessionParts` (`:80`), `SessionSender` (`:87`), `SessionReceiver`
  (`:95`), `SessionAbort` (`:104`); `sdk/src/ipc/grpc.rs`: `GrpcTransport`
  (`:149`), `connect` (`:158`), `connect_plaintext` (`:167`),
  `impl SessionTransport for GrpcTransport` (`:387`), `test_support::TestServer`
  (`:770`).

### Global registry look-ups

- `sdk/src/odbc/handles/registry.rs`: `type Registry` (`:65`),
  `static REGISTRY: OnceLock<RwLock<Registry>>` (`:67`), `static NEXT_HANDLE`
  (`:68`), `get` (`:98`), `get_env` (`:102`), `get_dbc` (`:109`), `get_stmt`
  (`:116`), `get_stmt_and_dbc` (`:128`), `get_desc` (`:139`), `alloc_env`
  (`:157`), `alloc_dbc` (`:161`), `alloc_stmt` (`:171`), `alloc_desc` (`:191`),
  `free_statements` (`:203`), `free_descriptors` (`:228`), `free` (`:246`).
- The finding's three files: `info.rs` **5** production look-ups (`:117`,
  `:153`, `:155`, `:157`, `:679`; test look-ups `:721`, `:1042`, `:1063`,
  `:1067`); `connect.rs` **5** production look-ups (`:86`, `:264`, `:564`,
  `:593`, `:602`; the finding's 7 includes 2 test look-ups `:748`, `:768`);
  `handles/statement.rs` **3** production look-ups (`:1027`, `:1028` in
  `supports_set_pos` `:1026`; `:1253` in `set_cursor_name_by_length`, called
  by `set_cursor_name` `:1192` and `set_cursor_name_wide` `:1203`).
- Additional production look-ups outside the finding's three files:
  `handles/connection.rs:158` (`release` `:153`), `handles/env.rs:452`
  (`restore_connections` `:444`), `enumerate.rs:98`, `:214`,
  `setup_glue.rs:334`, `:433` (6); and the FFI layer: `ffi/statement.rs`
  122, `ffi/connection.rs` 17 (including `SQLEndTran`'s `handles::get(id)` at
  `:793`), `ffi/env.rs` 2, `ffi/allocation.rs` 6, `ffi/cancel.rs` 7,
  `ffi/common.rs` 1 (`guard_with_handle` `:52`), `ffi/diagnostics.rs` 1
  (`with_diags` `:408`) — **156** production. Total production look-ups across
  `sdk/src/odbc/` are **175** (19 non-FFI + 156 FFI).
- Handle ownership and parent links: `Environment.connections` (`env.rs:42`),
  `Connection.env: EnvId` (`connection.rs:18`), `Connection.statements`
  (`:24`), `Connection.descriptors` (`:26`), `Statement.connection: DbcId`
  (`statement.rs:594`), `Statement.descriptor_handles: [AtomicUsize; 4]`
  (`:634`); ids in `handles/ids.rs` (`StmtId` `:12`, `DbcId` `:39`, `EnvId`
  `:66`, `DescId` `:93`, `WireConnId` `:120`, `WireStmtId` `:148`,
  `DescriptorParent` `:189`); `handles/mod.rs` exports (`:17-32`),
  `TEARDOWN_TIMEOUT` (`:43`). `Descriptor` (`descriptor/mod.rs:158`) holds
  `parent: DescriptorParent` (`:160`), `Descriptor::implicit` (`:183`),
  `Descriptor::explicit` (`:196`), `parent()` (`:213`).
- Test seams: `#[cfg(test)]` in-process `TestServer` (`ipc/grpc.rs:770`),
  `Sidecar::connect_grpc_plaintext` (`sidecar.rs:148`), `RecordingAbort`
  (`sidecar.rs:1178`), `test_sidecar` (`:1188`), `connect.rs` `Recording`
  `SidecarService` fixture (`:659`) and `Fixture::new` (`:737`),
  `test-trust-roots` feature (`sdk/Cargo.toml:23`,
  `sdk/src/odbc/ffi/test_trust.rs`), `test-harness` mock sidecar
  (`test-harness/src/bin/mock_sidecar/mod.rs`, `MOCK_SIDECAR_*`), and
  `test-harness/Cargo.toml` depending on `flex-odbc` with `test-trust-roots`.
- S7 `test-seams` feature gate (G8-13) is not yet implemented; the seven
  `SCRIPTED_*` statics currently ship in release (`oauth/browser.rs:277`,
  `oauth/device.rs:606`, `:608`, `oauth/discovery.rs:474`,
  `oauth/http.rs:975`, `odbc/auth/seams.rs:46`, `setup_engine/engine.rs:214`
  `SCRIPTED_DIALOG`).
- S1 `StmtState` and P1/P2 `CatalogCall`/`run_catalog`/handle-context
  extractor do not exist in the current tree (grep finds none); the seam
  lands after them.

The G8-12 anchors are partly stale: the finding cites
`sdk/src/sidecar.rs:838-847` for `TransportRuntime::connect`, but the current
tree has `TransportRuntime` at `:914` and `connect` at `:950-956` (hard-coded
`GrpcTransport::connect(plan)` at `:954`); the finding cites
`handles/env.rs:644` for `connect_plan`, but the current tree has it at
`:732-738`; the finding's `connect.rs` (7) includes 2 test look-ups (production
is 5). The finding's `info.rs` (5) and `handles/statement.rs` (3) are current.
The finding omits the other production look-ups (`handles/connection.rs:158`,
`handles/env.rs:452`, `enumerate.rs:98`, `:214`, `setup_glue.rs:334`, `:433`,
and the 156 FFI look-ups).

### Design tension

The host is a single crate (`flex-odbc`) whose ODBC domain is written against
the concrete `Sidecar` and the process-global `REGISTRY`. Domain tests therefore
need a live gRPC sidecar or the in-process `TestServer` plus a `GrpcClientPlan`,
and every domain function re-resolves its parent objects through the global
registry lock. The seam must remove both dependencies without changing the wire
protocol, the C ABI, the handle-token semantics, or the parent-child lifetime
rules.

## Decision

### 1. `SidecarClient`: the domain-facing client trait

Add a crate-internal, object-safe trait in `sdk/src/sidecar.rs` (the host's
`sidecar` module) that is the request, control, capability, and handshake
surface the ODBC domain uses:

```rust
/// The sidecar session surface the ODBC domain uses. Object-safe; stored as
/// `Arc<dyn SidecarClient>`.
pub(crate) trait SidecarClient: Send + Sync + 'static {
    fn request(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Duration>,
    ) -> Result<response::Body, IpcError>;
    fn request_until(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
    ) -> Result<response::Body, IpcError>;
    fn request_internal(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: CallDeadline,
        connection_id: u64,
    ) -> Result<response::Body, IpcError>;
    fn notify(
        &self,
        request_id: u64,
        body: request::Body,
        deadline: Option<Instant>,
    ) -> NotifyOutcome;
    fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome;
    fn shutdown(&self);

    fn set_supports_cancel(&self, supported: bool);
    fn set_supports_static_cursor(&self, supported: bool);
    fn set_supports_bookmarks(&self, supported: bool);
    fn set_supports_output_parameters(&self, supported: bool);
    fn set_supports_set_pos(&self, supported: bool);
    fn set_supports_enumeration(&self, supported: bool);
    fn set_supports_wide_decimal(&self, supported: bool);
    fn set_unimplemented_functions(&self, functions: Vec<String>);
    fn set_auth_capabilities(&self, capabilities: AuthCapabilities);
    fn set_supports_auth_refresh(&self, supported: bool);

    fn supports_auth_refresh(&self) -> bool;
    fn supports_static_cursor(&self) -> bool;
    fn supports_bookmarks(&self) -> bool;
    fn supports_output_parameters(&self) -> bool;
    fn supports_set_pos(&self) -> bool;
    fn supports_enumeration(&self) -> bool;
    fn supports_wide_decimal(&self) -> bool;
    fn auth_capabilities(&self) -> AuthCapabilities;
    fn unimplemented_functions(&self) -> Vec<String>;

    #[cfg(test)]
    fn session_is_dead(&self) -> bool;
}
```

- **Object safety and bounds.** Every method takes `&self`; there are no
  generic methods and no `Self: Sized` bounds. The trait is
  `Send + Sync + 'static` and is stored as `Arc<dyn SidecarClient>` in
  `Environment`, `Channel`, `Active`, `Reopen`, and `Reservation`. `Sidecar`
  is already `Send + Sync` (`Arc<Session>`, `TransportRuntime` with `Mutex` and
  `JoinHandle`, atomics, `Mutex<VecDeque>`), so it implements the trait
  directly with no wrapper.
- **Error types.** Request paths return `Result<response::Body, IpcError>`;
  `notify` returns `NotifyOutcome` (whose `Failed` carries `IpcError`); `cancel`
  returns `CancelOutcome`; `shutdown` is infallible and idempotent. The
  connector (decision 2) returns `SidecarError` (`Connect`, `Thread`, `Launch`,
  `Config`). `CallDeadline` is `pub(crate)` (`sdk/src/session.rs:724`), which
  is why the trait is `pub(crate)` rather than public API.
- **Handshake surface.** `run_handshake` (`sidecar.rs:797`) changes its first
  parameter from `&Sidecar` to `&dyn SidecarClient` and calls the trait's
  setters; `env_handshake_deadline` (`:739`) stays a free function. The
  handshake frames (`hello`, `alloc_env`) and the capability recording are
  unchanged. `run_handshake` is narrowed from `pub fn` to `pub(crate) fn` (no
  external consumer; see Visibility).
- **Concrete implementation.** `impl SidecarClient for Sidecar` delegates to
  the existing inherent methods; the inherent methods stay (the public
  `Sidecar` surface is unchanged). `TransportRuntime::start` (`:967`) already
  takes `Box<dyn SessionTransport>`; `SessionTransport` stays the lower
  transport seam and `SidecarClient` is the domain-facing seam above it.
- **Visibility.** The trait is crate-internal (`pub(crate)`), and the C ABI is
  unchanged. The `flex-odbc` crate is built as `cdylib` + `rlib`
  (`sdk/Cargo.toml`) and has no `publish = false`, so its `pub` items in `pub
  mod` chains (`sdk/src/lib.rs:25-39`, `odbc/mod.rs:18`, `handles/mod.rs:18-26`)
  are a public Rust surface. This ADR changes that surface: `run_handshake`
  (`sidecar.rs:797`), `install_sidecar` (`env.rs:226`), `sidecar_handle`
  (`env.rs:246`), `Connection::env` (`connection.rs:81`), `Statement::connection`
  (`statement.rs:691`), `Descriptor::parent` (`descriptor/mod.rs:213`), and
  `DescriptorParent` (`ids.rs:189`) are narrowed to `pub(crate)`, and
  `get_stmt_and_dbc` is removed from the public re-export. `Sidecar`'s public
  methods stay. `test-harness` is an external consumer of the rlib's public
  Rust API: `test-harness/tests/handle_encapsulation.rs` asserts the current
  `Connection.env: EnvId` (`:1626`), `Statement.connection: DbcId` (`:1613`),
  `DescriptorParent::Connection(DbcId)` (`:1474`), `get_stmt_and_dbc`
  (`:1842`), and the public re-export of `DescriptorParent` (`:29`, `:1514`);
  stage 2 updates that test to the explicit parent references and the narrowed
  visibility. `publish = false` is M3/`11-visibility-facade`, not this ADR.

### 2. `SidecarConnector`: the establishment seam and injection

Add a second crate-internal, object-safe trait that establishes a client from
a connection plan:

```rust
/// Establishes a sidecar client from a resolved connection plan.
pub(crate) trait SidecarConnector: Send + Sync + 'static {
    fn connect(&self, plan: &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError>;
}
```

- **Production implementation.** `GrpcSidecarConnector` is a unit struct in
  `sdk/src/sidecar.rs` whose `connect` delegates unconditionally to
  `launcher::acquire(plan)` (`launcher.rs:403`, which already handles
  `plan.launch.is_none()` by calling `Sidecar::connect_grpc(plan)` at
  `:404-406` and returns `Arc<Sidecar>`), and coerces the result to
  `Arc<dyn SidecarClient>`. `launcher::acquire` keeps its launch logic
  (`establishing` `:474`, `register_channel` `:769`, `release` `:838`); the
  connector is the single place that chooses launch versus operator-started
  mode. The concrete `Sidecar` and `GrpcTransport` stay; the criterion is that
  the hard-coded `connect_plan` call site is gone.
- **Injection into `Environment`.** `Environment` gains a
  `connector: Arc<dyn SidecarConnector>` field. `Environment::new()` uses
  `Arc::new(GrpcSidecarConnector)`; a `pub(crate) fn
  with_connector(connector: Arc<dyn SidecarConnector>) -> Self` constructor is
  the test and future injection point. `establish_sidecar` (`env.rs:143`) and
  `reopen` (`:387`) call `self.connector.connect(&plan)` instead of
  `connect_plan(&plan)`; `enumerate.rs:124` calls a `pub(crate)` helper on
  `Environment` that delegates to the connector, so enumeration uses the same
  establishment path. `handles::connect_plan` (`env.rs:732`) and its re-export
  (`handles/mod.rs:19`) are removed.
- **Plan/config injection for tests.** `establish_sidecar` still loads
  `DriverConfig::load()` (`env.rs:144`), builds the plan with
  `grpc_client_plan` (`:157`), and takes the `launcher::establishing` guard
  (`:168`) when `plan.launch.is_some()`. A `pub(crate) fn
  establish_with_plan(&self, plan: GrpcClientPlan) -> Result<(), String>` helper
  skips the config load and the launcher guard, calls
  `self.connector.connect(&plan)`, and runs `finish_establish`; production
  `establish_sidecar` keeps the config load and launcher guard and calls the
  helper. Fake tests call `establish_with_plan` with a synthetic
  `GrpcClientPlan` (`launch: None`) and a fake connector that ignores the plan.
  `registry.rs` gains `pub(crate) fn alloc_env_with_connector(connector:
  Arc<dyn SidecarConnector>) -> EnvId` (and a matching test entry for
  `enumerate_resolved`/`setup_glue`, which currently call `handles::alloc_env()`
  at `enumerate.rs:97` and `setup_glue.rs:333` and then `get_env` at `:98` and
  `:334`); the test entry accepts the injected environment/connector so those
  paths do not need the global registry or a live sidecar.
- **Channel and environment types.** `ChannelState::Open`, `Reopen::Acquired`,
  `Reservation::Acquired`, `Active.sidecar`, `Channel::install`,
  `Channel::reserve`, `Channel::finish_reopen`, `Channel::finish_acquired`,
  `Channel::sidecar`, `Channel::stop_and_take`, `Environment::install_sidecar`
  (`env.rs:226`), `Environment::sidecar_handle` (`:246`),
  `Environment::finish_establish` (`:200`), and `Environment::restore_connections`
  (`:444`) change from `Arc<Sidecar>`/`&Sidecar` to
  `Arc<dyn SidecarClient>`/`&dyn SidecarClient`. `Environment::sidecar_handle`
  returns `Option<Arc<dyn SidecarClient>>`; its two callers
  (`enumerate.rs:177` `supports_enumeration`, and the `ffi/env.rs:974` test
  `session_is_dead`) use trait methods.
- **No behavior change.** The connector returns the same `Sidecar` the current
  `connect_plan` returns; the handshake, capability bits, channel lifecycle,
  idle close, and launch behavior are unchanged.

### 3. Explicit parent handles and registry narrowing

Replace the parent tokens in the ODBC domain with explicit parent references,
and narrow the global registry to the handle table.

- **`Connection` holds its `Environment`.** `Connection` stores
  `env: Arc<Environment>` (and its own `handle: DbcId`) instead of
  `env: EnvId` (`connection.rs:18`). `Connection::env()` (`:81`) is narrowed to
  `pub(crate)` and returns the parent reference (`&Arc<Environment>` or a
  clone); `alloc_dbc` (`registry.rs:161`) resolves the environment once and
  passes the `Arc<Environment>` into `Connection::new` (`connection.rs:62`,
  changed from `pub(super)` to `pub(crate)` or a `#[cfg(test)]` constructor).
  `alloc_dbc` switches from `register` to `register_with` so the `DbcId` is
  passed into `Connection::new` and stored as `handle`. There is no cycle:
  `Environment.connections` tracks children by token and `Weak<Connection>`
  (below), not by `Arc<Connection>`.
- **`Statement` holds its `Connection`.** `Statement` stores
  `connection: Arc<Connection>` (and its own `handle: StmtId`) instead of
  `connection: DbcId` (`statement.rs:594`). `Statement::connection()` (`:691`)
  is narrowed to `pub(crate)` and returns the parent reference
  (`&Arc<Connection>` or a clone); `alloc_stmt` (`registry.rs:171`) resolves
  the connection once and passes the `Arc<Connection>` into `Statement::new`
  (`statement.rs:663`, changed from `pub(super)` to `pub(crate)` or a
  `#[cfg(test)]` constructor); `alloc_stmt` switches to `register_with` so the
  `StmtId` is stored as `handle`. `Statement::supports_set_pos`
  (`statement.rs:1026`) becomes `self.connection.env().supports_set_pos()` with
  no registry look-up.
- **Explicit descriptors hold their `Connection`.** `DescriptorParent`
  (`ids.rs:189`) becomes a `pub(crate)` enum:
  ```rust
  pub(crate) enum DescriptorParent {
      /// An implicit statement descriptor: the statement owns it, so the
      /// token is enough and avoids an `Arc<Statement>` cycle.
      Statement(StmtId),
      /// An explicit connection descriptor: holds the parent connection.
      Connection(Arc<Connection>),
  }
  ```
  `Descriptor::explicit` (`descriptor/mod.rs:196`) takes the
  `Arc<Connection>`; `alloc_desc` (`registry.rs:191`) resolves the connection
  once. The existing accessors are `statement()` (`ids.rs:198`) and
  `connection()` (`:206`); they compare the parent token. `Copy` is dropped
  (the `Arc` variant is not `Copy`); `PartialEq`, `Eq`, and `Hash` are
  implemented manually on the parent token, and `Descriptor::parent()`
  (`descriptor/mod.rs:213`) returns by value/clone and is narrowed to
  `pub(crate)`. The `parent()` tests (`descriptor/mod.rs:1595-1596`) and the
  `DescriptorParent` comparison in `ffi/statement.rs:7795` are updated.
  Implicit descriptors keep the `StmtId` token because `Statement` owns them
  (`Statement.ard`/`apd`/`ird`/`ipd`); an `Arc<Statement>` there would be a
  reference cycle.
- **Parent child sets hold `Weak` children.** `Environment.connections`
  (`env.rs:42`) becomes `Mutex<HashMap<usize, Weak<Connection>>>` and
  `Connection.statements` (`connection.rs:24`) becomes
  `Mutex<HashMap<usize, Weak<Statement>>>`; `Connection.descriptors` (`:26`)
  stays a token set (`HashSet<usize>`) because no domain code resolves a
  descriptor from its connection. The registry remains the strong owner of
  every handle object. The accessors `Environment::connections()` (`env.rs:83`)
  and `Connection::statements()` (`connection.rs:123`) change return type and
  are narrowed to `pub(crate)`; the iterator/drain call sites are updated
  (`registry.rs:208`, `:328`, `statement.rs:1248`, `ffi/connection.rs:851`,
  and the test at `ffi/allocation.rs:262`). `restore_connections` (`env.rs:444`)
  upgrades the `Weak<Connection>` instead of calling `get_dbc` (`:452`);
  `set_cursor_name_by_length` (`statement.rs:1220`) upgrades sibling
  `Weak<Statement>` values instead of calling `get_stmt` (`:1253`); a failed
  upgrade skips the freed sibling. To close the `Weak::upgrade` race with a
  concurrent free, `free`/`free_statements`/`free_descriptors` remove the child
  token from the parent map before dropping the registry entry, and the upgrade
  is followed by a liveness check (a `freed` flag or a registry token check) so
  a concurrent free is observed as today's `get_*` miss; a test covers the
  race.
- **Registry narrowed to the handle table.** `REGISTRY` (`registry.rs:67`)
  stays the token-to-object map (`HandleObject` with strong `Arc`s), with
  monotonic non-reused `NEXT_HANDLE` (`:68`), `get`/`get_env`/`get_dbc`/
  `get_stmt`/`get_desc` for FFI handle validation, and `alloc_*`/`free*`.
  `get_stmt_and_dbc` (`:128`) is removed: the FFI handle-context extractor
  (P1/P2) resolves the statement once and traverses `stmt.connection()` and
  `dbc.env()`. Domain modules (`odbc/connect.rs`, `odbc/info.rs`,
  `odbc/enumerate.rs`, `odbc/setup_glue.rs`, `handles/connection.rs`,
  `handles/env.rs`, `handles/statement.rs`) stop importing `get_env`/`get_dbc`/
  `get_stmt`; they receive resolved objects or traverse explicit parents.
- **FFI look-up reduction.** The 156 production FFI look-ups (statement 122,
  connection 17, env 2, allocation 6, cancel 7, common 1, diagnostics 1) are
  reduced by the P1/P2 handle-context extractor (`StmtCtx::resolve`,
  `DbcCtx::resolve`, and `DescCtx::resolve` for the descriptor entrypoints at
  `ffi/statement.rs:7773`, `:8290`, `:8299`, `:8342`, `:8584`, `:8603`,
  `:8783`, `:8904`, `:8907`, `:8923`, `:8963`): one registry look-up per
  entrypoint returns the resolved `Arc<Statement>`, `Arc<Connection>`, and
  `Arc<Environment>` (plus the optional parent statement for a descriptor); the
  entrypoint body uses the context. `SQLEndTran` (`ffi/connection.rs:793`,
  ENV-or-DBC) and `with_diags` (`ffi/diagnostics.rs:408`, any handle) resolve
  through the extractor. `guard_with_handle` (`ffi/common.rs:43`) keeps its
  boundary `handles::get(id)` (`:52`) for the panic diagnostic (or uses the
  extractor); it is the FFI boundary, not domain code. The 19 non-FFI
  production look-ups (info 5, connect 5, statement 3, connection 1, env 1,
  enumerate 2, setup_glue 2) are replaced by parent traversal or by passing the
  resolved context. The test helpers change signature accordingly: `alloc_env`
  (`registry.rs:157`) and `alloc_connect` (`connect.rs:146`, currently
  returning `(DbcId, SQLRETURN)`) return the `Arc`/context (or a context
  struct), and `free_test_connection`/`free_test_environment`
  (`connect.rs:592`, `:601`) take the resolved objects instead of tokens; the
  call sites `enumerate.rs:195`, `:200`, `setup_glue.rs:338`, `:345` are
  updated.
- **Preserved invariants.** Stale or mismatched tokens still miss the registry
  and return `SQL_INVALID_HANDLE`; parent-child tracking still blocks freeing a
  parent with live children (`HY010`); `SQLDisconnect` still invalidates a
  connection's statements and explicit descriptors (D1); no registry lock is
  held while taking an object lock or doing I/O; `Environment` still owns the
  single channel and its `hello`/`alloc_env` session (`ChannelState` `:61`,
  `Reopen` `:26`, `Reservation` `:36`, `Active` `:50`); the one-data-request
  slot and out-of-band cancel (ADR 0002) are unchanged.

### 4. Test seam

- **Fake client and connector.** A `#[cfg(test)]` `FakeSidecarClient`
  implements `SidecarClient` with scripted replies (a queue of
  `Result<response::Body, IpcError>`), recorded requests, configurable
  capability bits (including `auth_capabilities`) and `unimplemented_functions`,
  a recorded `shutdown` flag, a scripted `CancelOutcome`, and `session_is_dead`
  under the same cfg as the trait method. A `#[cfg(test)]`
  `FakeSidecarConnector` returns a shared `Arc<dyn SidecarClient>` and records
  the plans it was asked to connect. `Environment::with_connector(Arc::new(
  FakeSidecarConnector))` plus `establish_with_plan` (decision 2) builds an
  environment whose `establish_sidecar`, `reopen`, and enumeration use the
  fake; `alloc_env_with_connector` registers it for tests that go through the
  handle table.
- **Domain tests without a transport.** Connect, info, enumerate, setup-glue,
  and statement/connection behavior tests run against the fake client without
  `TestServer`, `connect_grpc_plaintext`, or a live gRPC sidecar. The existing
  transport and end-to-end tests keep using `TestServer` and the mock sidecar.
- **Not behind a feature.** Production uses the same trait
  (`GrpcSidecarConnector` + `Sidecar`); only the fake is test-gated. The fake is
  `#[cfg(test)]` for the domain tests in `sdk/src`; if an external test crate
  needs it, it is `#[cfg(any(test, feature = "test-seams"))]` and S7 owns that
  feature. This ADR adds no `test-seams` feature. The seam is the
  dependency-injection point that lets S7 (`11-test-seams-feature-gate`) gate
  the `SCRIPTED_*` statics behind `#[cfg(any(test, feature = "test-seams"))]`:
  the connector is the transport seam and the OAuth seams are the auth seam;
  they compose. When S7 lands, `Environment` holds both `connector` and
  `Seams`, with a combined constructor.
- **Existing seams stay.** `TestServer` (`ipc/grpc.rs:770`),
  `connect_grpc_plaintext` (`sidecar.rs:148`), `RecordingAbort` (`:1178`),
  `test_sidecar` (`:1188`), the `Recording` fixture (`connect.rs:659`),
  `test-trust-roots` (`sdk/Cargo.toml:23`), and the mock sidecar
  (`test-harness/src/bin/mock_sidecar/mod.rs`) stay. The mock sidecar and the
  conformance tiers stay green; no wire change.
- **New tests.** Fake-client domain tests; connector injection and plan
  recording; explicit parent resolution (no registry look-up in domain code);
  stale-handle `SQL_INVALID_HANDLE`; parent-child `HY010`; `SQLDisconnect`
  invalidation (D1); `Weak` child upgrade after free and the concurrent-free
  race; `set_cursor_name` sibling duplicate check through `Weak`;
  `restore_connections` through `Weak`; `run_handshake` against a fake client;
  object safety (`Arc<dyn SidecarClient>`/`Arc<dyn SidecarConnector>` compile
  checks).

### 5. Dependency on S1/P1/P2 and migration path

- **S1 (`StmtState` enum design debt).** S1 is not in the tree (the
  out-of-band discussion of 2026-12-18). The seam does not depend on S1's
  shape: it changes `Statement`'s parent reference and the sidecar client type,
  not the execution state. Stage 1 is independent of S1 and can land before it;
  stage 2 rebases over S1 if S1 lands first. The seam adds or changes no
  `StmtState` variant.
- **P1/P2 (`11-catalog-call-template`).** P1/P2 add `CatalogCall` +
  `run_catalog` and the handle-context extractor (`StmtCtx::resolve`/
  `DbcCtx::resolve`/`DescCtx::resolve`); neither is in the tree. Stage 2 lands
  after them: the extractor is the natural place to resolve explicit parents
  once per entrypoint and to replace `get_stmt_and_dbc`, and `run_catalog`
  takes the resolved context so the ten catalog entrypoints stop looking up the
  registry. If P1/P2 slip, either pull the extractor into stage 2 or keep the
  dual path (explicit parents alongside the registry look-ups) with an owner
  decision.
- **Stage 1 — seam traits and connector injection.** Add `SidecarClient`,
  `SidecarConnector`, `GrpcSidecarConnector`, and the `Environment` connector
  field/constructor; implement `SidecarClient for Sidecar`; change
  `Environment`/`Channel`/`run_handshake`/`enumerate` to
  `Arc<dyn SidecarClient>`; remove `connect_plan`; add the fake client and
  connector and the fake-client tests. Independent of S1/P1/P2. No behavior
  change; existing tests pass.
- **Stage 2 — explicit parent handles.** `Connection` holds
  `Arc<Environment>`; `Statement` holds `Arc<Connection>`; explicit
  `Descriptor` holds `Arc<Connection>`; parent child sets hold `Weak`
  children; domain look-ups are replaced by parent traversal; the FFI extractor
  is the only registry look-up site; `get_stmt_and_dbc` is removed;
  `test-harness/tests/handle_encapsulation.rs` is updated for the explicit
  parent references and the narrowed visibility (it currently asserts the token
  fields, `get_stmt_and_dbc`, and the `DescriptorParent` re-export). Follows
  P1/P2.
- **Stage 3 — removal.** Remove the domain `get_*` imports and any remaining
  `connect_plan` references. **Removal criterion:** zero production
  `registry::get_*` calls outside `handles/registry.rs`, the FFI handle-context
  extractor (`StmtCtx::resolve`/`DbcCtx::resolve`/`DescCtx::resolve`), and
  `guard_with_handle`'s panic-diagnostic look-up (`ffi/common.rs:52`);
  `connect_plan` gone; `TransportRuntime::connect`'s hard-coded
  `GrpcTransport::connect` reached only through `GrpcSidecarConnector`; all
  tests green; a guard (a test or script check added by the implementation
  task) fails on any new production `registry::get_*` call outside the allowed
  sites. The host is a single crate, so the criterion is the in-tree call sites
  plus the conformance tiers.
- **Dual path.** During stage 1 the concrete `Sidecar` is behind the trait;
  during stage 2 explicit parents coexist with the registry (the registry still
  owns identity and the FFI handle table). No wire change in any stage.

### 6. Relationship to existing ADRs

- **ADR 0003 decision 1 (amended).** The identity/lifetime layer stays:
  monotonic non-reused tokens, the registry owns identity, stale tokens yield
  `SQL_INVALID_HANDLE`, the parent tracks children, freeing a parent with live
  children is `HY010`, and `SQLDisconnect` invalidates statements and explicit
  descriptors. The amendment replaces "a child holds its parent's **token**,
  not an owning reference" with explicit parent references (`Connection` →
  `Arc<Environment>`, `Statement` → `Arc<Connection>`, explicit `Descriptor` →
  `Arc<Connection>`); the parent tracks children by token and `Weak` reference,
  so there is no cycle. `DescriptorParent` becomes `pub(crate)`.
- **ADR 0007 (unchanged).** `SessionTransport` stays the lower transport seam;
  `SidecarClient` is the domain-facing seam above it; the gRPC transport and
  the wire protocol are unchanged.
- **ADR 0018 (unchanged).** The sample-owned connection factory seam is
  sample-side, not the host.
- **ADR 0021 (unchanged).** `launcher::acquire`/`establishing`/
  `register_channel`/`release` stay; `GrpcSidecarConnector` wraps them.
- **ADR 0023 (unchanged).** The server SDK router is server-side; the host
  seam is client-side and does not depend on `crates/flex-odbc-server`.
- **Unaffected.** ADR 0002 (cancel), ADR 0008/0009/0011 (auth), ADR 0010
  (scroll fetch), ADR 0012 (attribute pass-through), ADR 0015 (conformance
  tiers), and ADR 0019 (enumeration) are unchanged; the seam preserves their
  behavior.

## Consequences

- The ODBC domain depends on `Arc<dyn SidecarClient>` and explicit parent
  references instead of the concrete `Sidecar` and global registry look-ups;
  domain tests can run against a fake client without a live gRPC sidecar or
  `TestServer`.
- `Environment` gains a connector field; `Channel`/`Active`/`Reopen`/
  `Reservation` store `Arc<dyn SidecarClient>`; `run_handshake` takes
  `&dyn SidecarClient`; `connect_plan` is removed.
- `Connection`/`Statement`/explicit `Descriptor` hold explicit parent
  references; `Environment.connections` and `Connection.statements` hold
  `Weak` children; the registry keeps identity and the handle table;
  `get_stmt_and_dbc` is removed.
- The FFI layer's 156 production look-ups are reduced by the P1/P2 extractor;
  the 19 non-FFI production look-ups are replaced by parent traversal.
- No wire change and no C ABI change. The rlib's public Rust surface changes:
  the traits are `pub(crate)`; `run_handshake`, `install_sidecar`,
  `sidecar_handle`, `Connection::env`, `Statement::connection`,
  `Descriptor::parent`, and `DescriptorParent` are narrowed to `pub(crate)`;
  `get_stmt_and_dbc` is removed from the public re-export; `Sidecar`'s public
  methods stay. `publish = false` is M3/`11-visibility-facade`.
- Staged migration: stage 1 is independent of S1/P1/P2; stage 2 follows
  P1/P2; dual-path during stages 1-2; the removal criterion is the
  zero-domain-look-up state with a guard.
- Docs updates and follow-up implementation tasks.

## Alternatives considered

- **Status quo (concrete `Sidecar` plus global registry).** Rejected: domain
  tests need a live gRPC sidecar or `TestServer`, every domain function
  re-resolves parents through the global lock, and the concrete dependency
  blocks a fake client.
- **Generics (`Environment<C: SidecarClient>`) instead of trait objects.**
  Rejected: the type parameter infects every handle type and the registry's
  `HandleObject` enum (which stores `Arc<Environment>` without a type
  parameter); `Arc<dyn SidecarClient>` keeps the registry and FFI types
  monomorphic, and the call is one per request, not a hot loop.
- **Registry-only (keep tokens, add a test-only registry reset or injection).**
  Rejected: the global `OnceLock<RwLock<Registry>>` is process-global; tests
  would still share state and the domain would still take the registry lock
  per call; explicit parents remove the look-ups and make the dependency graph
  explicit.
- **Explicit parents only (no client trait).** Rejected: the concrete
  `Sidecar` dependency remains and tests still need a transport.
- **Single `Sidecar` trait (client and connector combined).** Rejected: the
  connector is the establishment seam (launcher/plan injection) and the client
  is the per-session request surface; `Environment` holds one connector and one
  client per channel; splitting keeps the fake connector trivial and the client
  surface small.
- **Moving the seam into the server SDK (`crates/flex-odbc-server`).**
  Rejected: the server SDK is the sidecar side (ADR 0023); the host seam is
  client-side and must not depend on the server crate (the host depends only on
  `flex-odbc-proto`); the wire protocol is unchanged.
- **`SessionTransport`-only seam (inject a fake `SessionTransport`).**
  Rejected: it still runs the real `Sidecar` session, threads, and round-trip
  slot and requires a `GrpcClientPlan`; a fake `SidecarClient` tests the ODBC
  domain directly without threads or a transport. `SessionTransport` stays the
  lower seam for transport tests.
- **Keeping `get_stmt_and_dbc` as the only look-up.** Rejected: it is a
  registry look-up per fetch/get-data; the extractor resolves once per
  entrypoint and parent traversal replaces the second look-up.

## Follow-ups

- Implementation tasks: stage 1 (seam traits, connector injection, fake client
  tests; independent of S1/P1/P2), stage 2 (explicit parents, registry
  narrowing, FFI extractor integration; after P1/P2), stage 3 (removal of
  `connect_plan` and domain look-ups).
- A guard (test or script) for the zero-domain-look-up removal criterion.
- Docs updates: module docs in `sdk/src/sidecar.rs` and
  `sdk/src/odbc/handles/`, and the S6 deferred item in `docs/deferred/open.md`.
- `docs/deferred/open.md`: S6 is ADR-pending until the implementation lands.
- The owner approves this ADR; Status stays `Proposed` until then.
