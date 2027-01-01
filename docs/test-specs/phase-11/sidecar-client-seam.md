# Sidecar client seam and explicit handle parents (Phase 11, tooling)

Plan task: `sidecar-client-seam`. Design authority:
`docs/adr/0024-sidecar-client-seam.md` (S6, G8-12/G8-30).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: ADR 0024 is a behavior-neutral
host-internal refactor with no ODBC reference page. There is no SQL Server
scenario, no `ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline
JSON, no `PENDING_REPLAY` entry, and no `docs/archive/deferred.md` deviation entry.
Nothing under `tools/sqlserver-baseline/` or `test-data/expected/` changes. The
tester changes only this spec, `test-harness/tests/sidecar_client_seam.rs`,
`test-harness/tests/handle_encapsulation.rs`, and
`docs/test-specs/phase-11/handle-encapsulation.md`. The coder implements the
seam, the explicit parent handles, the registry narrowing, the fake
client/connector, the named tests, the module docs, and the S6 deferred
resolution.

## Scope

In scope (no wire, proto, C ABI, or ODBC behavior change):

1. **`SidecarClient` and `SidecarConnector` (`sdk/src/sidecar.rs`).**
   - Add the crate-internal, object-safe `SidecarClient: Send + Sync + 'static`
     trait and `impl SidecarClient for Sidecar`. The inherent `Sidecar` methods
     stay.
   - Add the crate-internal, object-safe
     `SidecarConnector: Send + Sync + 'static` trait and the unit struct
     `GrpcSidecarConnector` whose `connect` delegates to `launcher::acquire(plan)`
     and coerces `Arc<Sidecar>` to `Arc<dyn SidecarClient>`.
   - Change `run_handshake` to take `&dyn SidecarClient` and narrow it to
     `pub(crate)`.
   - Change `Channel`/`Active`/`Reopen`/`Reservation`/`Environment`/`Session`
     to hold or return `Arc<dyn SidecarClient>` instead of `Arc<Sidecar>`;
     `Environment::install_sidecar` and `Environment::sidecar_handle` are
     narrowed to `pub(crate)` and use the trait.
2. **Connector injection (`sdk/src/odbc/handles/env.rs`, `registry.rs`,
   `enumerate.rs`, `setup_glue.rs`).**
   - `Environment` gains `connector: Arc<dyn SidecarConnector>`; `Environment::new()`
     uses `Arc::new(GrpcSidecarConnector)`.
   - Add `pub(crate) fn with_connector(connector: Arc<dyn SidecarConnector>) -> Self`.
   - Add `pub(crate) fn establish_with_plan(&self, plan: GrpcClientPlan) -> Result<EnvReady, EstablishFailure>`
     (config load and launcher guard skipped; connects through the connector
     and runs `finish_establish`). `establish_sidecar` keeps the config load and
     launcher guard and calls the connector path.
   - Add `pub(crate) fn connect_sidecar(&self, plan: &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError>`
     on `Environment`, delegating to `self.connector.connect(plan)`; `reopen`
     and `enumerate.rs` use it.
   - Remove `connect_plan` and its re-export from `handles/mod.rs`.
   - Add `pub(crate) fn alloc_env_with_connector(connector: Arc<dyn SidecarConnector>) -> EnvId`
     in `registry.rs`; `alloc_env()` keeps returning `EnvId` for FFI.
3. **Explicit parent handles (`connection.rs`, `statement.rs`, `ids.rs`,
   `descriptor/mod.rs`, `registry.rs`, `ffi/common.rs`).**
   - `Connection` stores `env: Arc<Environment>` and `handle: DbcId`;
     `Connection::env()` is `pub(crate)` and returns the parent reference.
   - `Statement` stores `connection: Arc<Connection>` and `handle: StmtId`;
     `Statement::connection()` is `pub(crate)` and returns the parent reference.
   - `DescriptorParent` becomes a `pub(crate)` enum with
     `Statement(StmtId)` and `Connection(Arc<Connection>)`, no `Copy`, with
     manual `PartialEq`, `Eq`, and `Hash` on the parent token; its accessors
     `statement()` and `connection()` stay and compare the parent token.
   - `Descriptor::explicit` takes `Arc<Connection>`; `Descriptor::parent()` is
     `pub(crate)` and returns by value/clone.
   - `Environment.connections` becomes `Mutex<HashMap<usize, Weak<Connection>>>`;
     `Connection.statements` becomes
     `Mutex<HashMap<usize, Weak<Statement>>>`; `Connection.descriptors` stays
     `Mutex<HashSet<usize>>`. `Environment::connections()` and
     `Connection::statements()` are `pub(crate)` and return the new map types.
   - `free`/`free_statements`/`free_descriptors` remove the child token from the
     parent map before dropping the registry entry; a child upgrade is followed
     by a liveness check so a concurrent free is observed as a registry miss.
   - `registry::get_stmt_and_dbc` is removed (function and re-export).
   - `StmtCtx::resolve`/`DbcCtx::resolve`/`DescCtx::resolve` in
     `ffi/common.rs` are the only FFI look-up sites; `SQLEndTran` and
     `with_diags` resolve through the extractor/context; domain modules stop
     calling `registry::get_*`.
   - Test helpers change to resolved objects: `free_test_connection` /
     `free_test_environment` (`connect.rs`) take resolved objects instead of
     tokens; `alloc_connect` returns the resolved context/`Arc` it allocates
     (or a context carrying it); `enumerate.rs`/`setup_glue.rs` call sites are
     updated and no production look-up remains there.
4. **Visibility narrowing.** `run_handshake`, `install_sidecar`,
   `sidecar_handle`, `Connection::env`, `Statement::connection`,
   `Descriptor::parent`, `DescriptorParent`, `Environment::connections`,
   `Connection::statements`, and the traits are `pub(crate)`; `DescriptorParent`
   and `get_stmt_and_dbc` are not publicly re-exported. `Sidecar`'s public
   methods stay.
5. **Test seam.** `#[cfg(test)]` `FakeSidecarClient` (scripted replies, recorded
   requests, configurable `SidecarCapabilities`/`GetInfoValue`s/`AuthCapabilities`,
   recorded `shutdown`, scripted `CancelOutcome`, `session_is_dead`) and
   `#[cfg(test)]` `FakeSidecarConnector` (shared `Arc<dyn SidecarClient>`,
   recorded plans), plus the named unit tests in "Required new tests".
6. **Docs and deferred resolution.** Module docs in `sdk/src/sidecar.rs` and
   `sdk/src/odbc/handles/mod.rs`; resolve
   `DEF-2026-12-18-sidecar-client-seam-adr` in `docs/archive/deferred/open.md` and
   `docs/archive/deferred/archive/2026-12.md`, and update the `docs/archive/deferred.md` open
   count (see "Docs changes").

Out of scope:

- No wire-protocol, proto field, capability bit, or `PROTOCOL_VERSION` change.
- No C ABI or exported-symbol change; no ODBC behavior or SQLSTATE change.
- No `test-seams` feature (S7 owns it); the fake is `#[cfg(test)]` only.
- No `publish = false` / visibility facade (M3, `11-visibility-facade`).
- No `StmtState` redesign (S1) and no `CatalogCall`/`run_catalog` redesign.
- No new dependencies.
- No edit to `docs/adr/`, `scripts/`, `proto/`, `samples/`, `test-data/`, or
  `tools/`.

## Current verified anchors (adaptation to the current tree)

ADR 0024 was written against an earlier tree; several anchors moved or changed
shape. The coder implements the ADR decisions against the current tree with
these recorded adaptations:

| ADR anchor / statement | Current tree |
| --- | --- |
| `sidecar.rs` capability setters/getters (`set_supports_*`, `unimplemented_functions`) | One `SidecarCapabilities` struct with `capabilities()` / `install_capabilities(SidecarCapabilities)`, `auth_capabilities()`, `get_info_values()` / `install_get_info_values(Vec<GetInfoValue>)`, `session_is_dead()` (`#[cfg(test)]`). The trait exposes that surface, not individual setters. |
| `Sidecar::notify(request_id, body, deadline)` | `notify(request_id, body, deadline: Option<Instant>, frame: &'static str, report: TeardownFailureReporter) -> NotifyOutcome` (`sidecar.rs:510`); the trait method keeps all five parameters. |
| `request` / `request_until` / `request_internal` | `request: pub fn` (`:342`), `request_until: pub(crate) fn` (`:354`), `request_internal: pub(crate) fn` (`:487`); `request_as` stays private. |
| `run_handshake` narrowed from `pub fn` | Already `pub(crate) fn` at `sidecar.rs:831`; only the first parameter changes from `&Sidecar` to `&dyn SidecarClient`. |
| `establish_with_plan -> Result<(), String>` | `establish_sidecar` returns `Result<EnvReady, EstablishFailure>` (`env.rs:449`); `establish_with_plan` returns the same type and takes `plan: GrpcClientPlan`. |
| `connect_plan` at `env.rs:732` | `env.rs:1158`, called from `establish_sidecar` (`:463`), `reopen` (`:773`), `enumerate.rs:149`; re-exported at `handles/mod.rs:19`. |
| `Environment` holds channel/config/info fields | `Environment` owns `default_session: Arc<Session>` and per-driver-key `sessions: Mutex<BTreeMap<String, Arc<Session>>>`; `Session` holds the channel, capabilities, info, normalizer, and trace config. `Session` becomes the `Arc<dyn SidecarClient>` holder (`env.rs:960` region). |
| `StmtCtx`/`DbcCtx` absent (P1/P2 pending) | `StmtCtx::resolve` and `DbcCtx::resolve` exist in `ffi/common.rs` (`:97`, `:121`); `DescCtx` does not exist yet and is added here. `StmtCtx::resolve` still calls `get_stmt_and_dbc` (`:101`). |
| `ffi/statement.rs` monolith | Split into `ffi/statement/{mod,attributes,catalog,descriptor,exec,fetch,array}.rs`. |
| `DescriptorParent` derives `Copy` and is re-exported | `ids.rs:189` derives `Debug, Clone, Copy, PartialEq, Eq, Hash`; re-exported at `handles/mod.rs:22`. |
| `Connection.env: EnvId`, `Statement.connection: DbcId` | Same; neither struct stores a `handle` field today. |
| `ffi/trace.rs` not listed | `ffi/trace.rs` exists and calls `handles::get` in its boundary wrappers `traced_handle` (`:101`) and `traced_alloc_env` (`:159`); it is treated as an FFI boundary like `guard_with_handle` (documented adaptation). |

Line counts at the base commit (used by the line-budget constraint below):

| File | Lines |
| --- | --- |
| `sdk/src/odbc/descriptor/mod.rs` | 7194 |
| `sdk/src/odbc/ffi/trace.rs` | 4565 |
| `sdk/src/odbc/connect.rs` | 3548 |
| `sdk/src/odbc/handles/env.rs` | 3144 |
| `sdk/src/odbc/info.rs` | 3019 |
| `sdk/src/odbc/ffi/statement/mod.rs` | 2837 |
| `sdk/src/sidecar.rs` | 2779 |
| `sdk/src/launcher.rs` | 2883 |
| `sdk/src/odbc/ffi/diagnostics.rs` | 2519 |
| `sdk/src/odbc/handles/statement.rs` | 2236 |
| `sdk/src/odbc/ffi/connection.rs` | 2180 |
| `sdk/src/odbc/ffi/env.rs` | 1701 |
| `sdk/src/odbc/ffi/statement/descriptor.rs` | 1243 |
| `sdk/src/odbc/ffi/statement/attributes.rs` | 1083 |
| `sdk/src/odbc/setup_glue.rs` | 1052 |
| `sdk/src/odbc/ffi/catalog.rs` | 995 |
| `sdk/src/odbc/handles/channel.rs` | 675 |
| `sdk/src/odbc/handles/registry.rs` | 547 |
| `sdk/src/odbc/ffi/allocation.rs` | 528 |
| `sdk/src/odbc/handles/connection.rs` | 517 |
| `sdk/src/odbc/enumerate.rs` | 450 |
| `sdk/src/odbc/ffi/common.rs` | 304 |
| `sdk/src/odbc/handles/ids.rs` | 244 |
| `sdk/src/odbc/handles/mod.rs` | 52 |

## Target contract

### 1. Traits (`sdk/src/sidecar.rs`)

```rust
pub(crate) trait SidecarClient: Send + Sync + 'static {
    fn request(&self, request_id: u64, body: request::Body, deadline: Option<Duration>)
        -> Result<response::Body, IpcError>;
    fn request_until(&self, request_id: u64, body: request::Body, deadline: CallDeadline)
        -> Result<response::Body, IpcError>;
    fn request_internal(&self, request_id: u64, body: request::Body, deadline: CallDeadline,
        connection_id: u64) -> Result<response::Body, IpcError>;
    fn notify(&self, request_id: u64, body: request::Body, deadline: Option<Instant>,
        frame: &'static str, report: TeardownFailureReporter) -> NotifyOutcome;
    fn cancel(&self, request_id: u64, target: CancelTarget) -> CancelOutcome;
    fn shutdown(&self);
    fn capabilities(&self) -> SidecarCapabilities;
    fn install_capabilities(&self, capabilities: SidecarCapabilities);
    fn get_info_values(&self) -> Vec<GetInfoValue>;
    fn install_get_info_values(&self, values: Vec<GetInfoValue>);
    fn auth_capabilities(&self) -> AuthCapabilities;
    #[cfg(test)]
    fn session_is_dead(&self) -> bool;
}

pub(crate) trait SidecarConnector: Send + Sync + 'static {
    fn connect(&self, plan: &GrpcClientPlan)
        -> Result<Arc<dyn SidecarClient>, SidecarError>;
}

pub(crate) struct GrpcSidecarConnector;
```

- Every trait method takes `&self`; no method has generic parameters, and the
  traits are object-safe (`Arc<dyn SidecarClient>`, `Arc<dyn SidecarConnector>`).
- `impl SidecarClient for Sidecar` delegates to the existing inherent methods;
  `impl SidecarConnector for GrpcSidecarConnector` delegates to
  `launcher::acquire(plan)` and coerces to `Arc<dyn SidecarClient>`.
- `run_handshake` signature:
  `pub(crate) fn run_handshake(sidecar: &dyn SidecarClient, first_request_id: u64, deadline: Duration) -> Result<u64, EstablishFailure>`.
- `SidecarClient`/`SidecarConnector` are `pub(crate)` (they mention
  `CallDeadline`, itself `pub(crate)`).
- `Sidecar`'s public inherent methods stay; `Sidecar::connect_grpc` stays
  reachable from `launcher::acquire` / `GrpcSidecarConnector`.

### 2. Connector injection

- `Environment` has a field `connector: Arc<dyn SidecarConnector>`;
  `Environment::new()` uses `Arc::new(GrpcSidecarConnector)`.
- `Environment::with_connector(connector: Arc<dyn SidecarConnector>) -> Self` is
  `pub(crate)`.
- `Environment::establish_with_plan(&self, plan: GrpcClientPlan) -> Result<EnvReady, EstablishFailure>`
  is `pub(crate)`: it skips the driver-config load and the launcher
  `establishing` guard, calls `self.connector.connect(&plan)`, and runs
  `finish_establish` (with the default/session dialect). Production
  `establish_sidecar` keeps config load and launcher guard and uses the same
  connector path.
- `Environment::connect_sidecar(&self, plan: &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError>`
  is `pub(crate)` and delegates to `self.connector.connect(plan)`. `reopen` and
  `enumerate.rs` call it; `connect_plan` is deleted everywhere (definition,
  calls, re-export).
- `handles::registry::alloc_env_with_connector(connector: Arc<dyn SidecarConnector>) -> EnvId`
  is `pub(crate)`; `alloc_env()` stays `pub fn () -> EnvId` for FFI.
- `ChannelState::Open`, `Reopen::Acquired`, `Reservation::Acquired`,
  `Active.sidecar`, `Channel::{install, reserve, finish_reopen, finish_acquired,
  sidecar, stop_and_take}`, `Session::{install_sidecar, sidecar_handle}`,
  `Environment::{install_sidecar, sidecar_handle, finish_establish,
  install_probe_session, restore_connections_on}` use `Arc<dyn SidecarClient>`/
  `&dyn SidecarClient`. `Environment::sidecar_handle` returns
  `Option<Arc<dyn SidecarClient>>`.
- No behavior change: the connector returns the same client the old
  `connect_plan` returned; handshake, capability bits, channel lifecycle, idle
  close, and launch behavior are unchanged.

### 3. Explicit parent handles and registry narrowing

- `Connection` fields: `env: Arc<Environment>` and `handle: DbcId`;
  `Connection::new`/`new_with_session` take the resolved `Arc<Environment>` and
  the `DbcId`; `alloc_dbc` resolves the environment once and uses
  `register_with` so the `DbcId` is stored. `Connection::env()` is `pub(crate)`
  and returns the parent reference (`&Arc<Environment>` or a clone).
- `Statement` fields: `connection: Arc<Connection>` and `handle: StmtId`;
  `Statement::new` takes the resolved `Arc<Connection>` and `StmtId`;
  `alloc_stmt` resolves the connection once and uses `register_with`.
  `Statement::connection()` is `pub(crate)` and returns the parent reference.
  `Statement::supports_set_pos` reads `self.connection.env()` with no registry
  look-up.
- `DescriptorParent` (`sdk/src/odbc/handles/ids.rs`) is
  `pub(crate) enum DescriptorParent { Statement(StmtId), Connection(Arc<Connection>) }`
  using `super::connection::Connection` (ids.rs non-test code keeps no
  `crate::` path). It does not derive `Copy`; `PartialEq`, `Eq`, and `Hash` are
  implemented manually on the parent token (the `StmtId` for `Statement`, the
  `Connection::handle`/`DbcId` for `Connection`). `statement()` and
  `connection()` accessors stay and return the parent token.
- `Descriptor::explicit(connection: Arc<Connection>)`; `alloc_desc` resolves the
  connection once. `Descriptor::parent()` is `pub(crate)` and returns
  `DescriptorParent` by value/clone.
- `Environment.connections: Mutex<HashMap<usize, Weak<Connection>>>`;
  `Connection.statements: Mutex<HashMap<usize, Weak<Statement>>>`;
  `Connection.descriptors: Mutex<HashSet<usize>>` unchanged.
  `Environment::connections()` and `Connection::statements()` are `pub(crate)`
  and return the new types.
- `restore_connections_on` iterates the connection tokens, upgrades the `Weak`,
  and skips a failed upgrade; `set_cursor_name_by_length` upgrades sibling
  statement `Weak`s and skips freed siblings; `free`, `free_statements`, and
  `free_descriptors` remove child tokens from the parent map before the registry
  entry is dropped, and the upgrade is followed by a liveness check so a
  concurrent free is observed as the old `get_*` miss.
- `get_stmt_and_dbc` is removed from `registry.rs` and `handles/mod.rs`.
- `ffi/common.rs` keeps `guard_with_handle`'s boundary `handles::get(id)` and
  has the only other allowed FFI look-ups: `StmtCtx::resolve` (one `get_stmt`,
  parent traversal to the connection), `DbcCtx::resolve` (one `get_dbc`), and
  the new `DescCtx::resolve` (one `get_desc`). `finish_connection_error` and
  `resolve_env` use `dbc.env()` instead of `get_env`. `SQLEndTran`
  (`ffi/connection.rs`) and `with_diags` (`ffi/diagnostics.rs`) resolve through
  the extractor/context. `ffi/trace.rs`'s `traced_handle`/`traced_alloc_env`
  are treated as boundary wrappers (like `guard_with_handle`) and may keep
  `handles::get`.
- Domain modules (`odbc/connect.rs`, `odbc/info.rs`, `odbc/enumerate.rs`,
  `odbc/setup_glue.rs`, `handles/connection.rs`, `handles/env.rs`,
  `handles/statement.rs`) have zero production `registry::get_*` calls; they
  traverse explicit parents or receive resolved objects.
- Test helpers: `free_test_connection` and `free_test_environment` in
  `connect.rs` take the resolved objects (`&Arc<Connection>`/`&Arc<Environment>`
  or the context) instead of `DbcId`/`EnvId`; `alloc_connect` returns the
  allocated connection context (id + `Arc<Connection>`/outcome) so callers do
  not re-resolve the DBC; `enumerate.rs` and `setup_glue.rs` call sites are
  updated.
- Preserved invariants: stale/mismatched tokens still miss the registry and
  return `SQL_INVALID_HANDLE`; freeing a parent with live children is
  `HY010`; `SQLDisconnect` invalidates live statement and explicit descriptor
  handles (D1); no registry lock is held while taking an object lock or doing
  I/O; the single channel/`hello`/`alloc_env` session and the one-data-request
  slot/out-of-band cancel (ADR 0002) are unchanged.

### 4. Visibility

`pub(crate)` (not plain `pub`): `SidecarClient`, `SidecarConnector`,
`GrpcSidecarConnector`, `run_handshake`, `Environment::install_sidecar`,
`Environment::sidecar_handle`, `Environment::connections`,
`Connection::env`, `Connection::statements`, `Statement::connection`,
`Descriptor::parent`, `DescriptorParent`, `Environment::with_connector`,
`Environment::establish_with_plan`, `Environment::connect_sidecar`,
`registry::alloc_env_with_connector`. `DescriptorParent` and
`get_stmt_and_dbc` are not publicly re-exported from `handles` (a plain
`pub use` must not name them; `pub(crate) use` is fine). `Sidecar`'s public
methods stay; the C ABI is unchanged.

### 5. Test seam and required new tests

`#[cfg(test)]` `FakeSidecarClient` and `FakeSidecarConnector` live in
`sdk/src` (for example in a `#[cfg(test)]` module in `sidecar.rs` or
`handles/env.rs`); they must not appear in non-test code. The fake client
implements `SidecarClient` with scripted replies, recorded requests,
configurable `SidecarCapabilities`/`GetInfoValue`s/`AuthCapabilities`, a
recorded `shutdown`, a scripted `CancelOutcome`, and `session_is_dead`; the fake
connector implements `SidecarConnector`, returns a shared `Arc<dyn SidecarClient>`,
and records the `GrpcClientPlan`s it receives.

Required new tests in `sdk/src` (exact `fn` names; `#[test]` under `#[cfg(test)]`):

| Test | Covers |
| --- | --- |
| `fake_client_drives_domain_requests_without_a_transport` | Connect/info/statement domain path against `FakeSidecarClient` without `TestServer` or a live sidecar |
| `fake_connector_records_establishment_plans` | `Environment::with_connector` + `establish_with_plan` / `alloc_env_with_connector` record the plan |
| `run_handshake_against_a_fake_client` | `run_handshake(&dyn SidecarClient, ..)` records hello/alloc_env and capabilities |
| `sidecar_client_and_connector_are_object_safe` | `Arc<dyn SidecarClient>` and `Arc<dyn SidecarConnector>` compile and dispatch |
| `explicit_parent_resolution_skips_the_registry` | `Connection::env`/`Statement::connection`/`Descriptor::parent` traversal without `registry::get_*` |
| `stale_handle_is_invalid_handle` | Freed/stale tokens still return `SQL_INVALID_HANDLE` |
| `parent_with_live_children_is_hy010` | Freeing ENV/DBC with live children is `SQL_ERROR`/`HY010` |
| `sql_disconnect_invalidates_statement_and_descriptor_handles` | D1: statements and explicit descriptors are invalid after `SQLDisconnect` |
| `weak_child_upgrade_observes_concurrent_free` | `Weak` upgrade + liveness check observes a concurrent free |
| `set_cursor_name_duplicate_check_uses_sibling_weak` | Sibling duplicate check upgrades `Weak<Statement>` and skips freed siblings |
| `restore_connections_upgrades_weak_children` | Reopen restores allocated DBCs by upgrading `Weak<Connection>` |
| `free_child_removes_parent_token_before_registry_drop` | Parent token removed before the registry drop |
| `fake_client_records_shutdown_and_cancel_outcome` | Fake client records `shutdown` and returns the scripted `CancelOutcome` |
| `fake_client_configures_capabilities_and_info_values` | Fake client exposes configured `SidecarCapabilities`, `GetInfoValue`s, and `AuthCapabilities` |

Existing transport/end-to-end tests keep using `TestServer` and the mock
sidecar; the fake adds no feature gate.

### 6. Removal criterion and guard

Removal criterion (ADR 0024 §5 stage 3): zero production `registry::get_*`
calls outside `handles/registry.rs`, the FFI context resolves
(`StmtCtx::resolve`, `DbcCtx::resolve`, `DescCtx::resolve`) and
`guard_with_handle` in `ffi/common.rs`, plus the boundary wrappers in
`ffi/trace.rs`; `connect_plan` gone; `get_stmt_and_dbc` gone;
`TransportRuntime::connect`'s hard-coded `GrpcTransport::connect` reached only
through `GrpcSidecarConnector`; all tests green.

The guard is the `sidecar_client_seam` contract test: it scans non-test code
under `sdk/src` (comments, strings, and `#[cfg(test)]` items stripped) for calls
to `get_env(`, `get_dbc(`, `get_stmt(`, `get_desc(`, `get_stmt_and_dbc(`, and
`handles::get(`/`super::get(`/`registry::get(`, and fails on any occurrence
outside the allowed sites above. `ffi/connection.rs` and
`ffi/diagnostics.rs` must have zero look-ups. A new production look-up fails
the test.

## Docs changes (coder)

- Module docs: add/refresh the `//!` module doc in `sdk/src/sidecar.rs`
  describing the `SidecarClient`/`SidecarConnector` seam and
  `GrpcSidecarConnector`, and in `sdk/src/odbc/handles/mod.rs` describing the
  registry as the handle table, explicit parent references, and `Weak` child
  maps.
- Resolve `DEF-2026-12-18-sidecar-client-seam-adr`:
  - In `docs/archive/deferred/archive/2026-12.md`, change the S6 entry's heading status
    from `open` to `resolved (2026-12-22, sidecar-client-seam)` (or the landing
    date) and add a `- Resolved:` paragraph naming the seam, explicit parents,
    registry narrowing, and removal guard.
  - Remove the S6 entry from `docs/archive/deferred/open.md`.
  - Update the open count in `docs/archive/deferred.md` (currently 63 open items; the
    archive index count is unchanged) and run `.\scripts\check-backlog.ps1`
    (or the docs check in `gate.ps1`) to confirm the counts and links.
- The module-doc test checks only identifier mentions (`SidecarClient`,
  `SidecarConnector` in `sidecar.rs`'s leading `//!` block; `Weak` and
  `parent` in `handles/mod.rs`'s leading `//!` block).

## Constraints

- Windows PowerShell 7 (`pwsh`) for `cargo`; `--test-threads=1` for all test
  runs.
- Gate: `cargo fmt --all -- --check`,
  `cargo clippy --workspace --all-targets -- -D warnings`,
  `.\scripts\test.ps1 -Parallel`, and `.\scripts\gate.ps1`.
- Line budget (`scripts/check-rs-line-budget.ps1`): files above 3000 lines at
  the base may not grow: `sdk/src/odbc/descriptor/mod.rs` (7194),
  `sdk/src/odbc/ffi/trace.rs` (4565), `sdk/src/odbc/connect.rs` (3548),
  `sdk/src/odbc/handles/env.rs` (3144), `sdk/src/odbc/info.rs` (3019). New
  logic goes in new modules or in files under 3000 lines (`sidecar.rs` 2779,
  `ffi/common.rs` 304, `enumerate.rs` 450, `setup_glue.rs` 1052,
  `registry.rs` 547, `connection.rs` 517, `ids.rs` 244, `ffi/statement/mod.rs`
  2837 with 163 lines of headroom). If a grandfathered file must shrink first,
  extract a module rather than adding lines.
- `cargo fmt` and clippy (`-D warnings`) clean; no new dependencies.
- `scripts/test-dm.ps1` is operator-run; do not run it in the lane.
- No commit by the tester; the architect commits the fixture and re-checkpoints
  `fixture-committed`.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo test -q -p flex-odbc-test-harness --test sidecar_client_seam -- --test-threads=1
cargo test -q -p flex-odbc-test-harness --test handle_encapsulation -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
.\scripts\gate.ps1
```

After implementation, both contract binaries are green, the 14 named unit tests
exist and pass, the guard reports zero disallowed look-ups, the existing
unit/ABI/SDK-conformance/cross-implementation/golden suites stay green, and the
S6 deferred item is resolved with the open count updated.

## Test contract

`test-harness/tests/sidecar_client_seam.rs` is the executable form of this
spec. It is red on the current tree and green once the coder implements the
refactor. It uses `std` only and reads repository files relative to
`CARGO_MANIFEST_DIR`'s parent. It normalizes CRLF to LF, strips Rust comments
and string literals (including raw strings) before scanning, strips
`#[cfg(test)]` items for non-test assertions, and tokenizes cleaned source so
formatting does not matter.

| Test | Assertion |
| --- | --- |
| `sidecar_client_trait_is_object_safe_and_complete` | `sidecar.rs` defines `pub(crate) trait SidecarClient: Send + Sync + 'static` with `&self` non-generic methods `request`, `request_until`, `request_internal`, `notify` (5 params), `cancel`, `shutdown`, `capabilities`, `install_capabilities`, `get_info_values`, `install_get_info_values`, `auth_capabilities`, and `session_is_dead`; `impl SidecarClient for Sidecar`; `run_handshake` takes `&dyn SidecarClient` and is `pub(crate)` |
| `sidecar_connector_and_environment_injection` | `sidecar.rs` defines `pub(crate) trait SidecarConnector` with `connect(&self, &GrpcClientPlan) -> Result<Arc<dyn SidecarClient>, SidecarError>`, `struct GrpcSidecarConnector`, and `impl SidecarConnector for GrpcSidecarConnector`; `Environment.connector` is `Arc<dyn SidecarConnector>`; `with_connector`, `establish_with_plan`, and `connect_sidecar` exist and are `pub(crate)`; `establish_sidecar`/`reopen`/`enumerate.rs` use the connector; `alloc_env_with_connector` exists in `registry.rs`; `connect_plan` is absent from non-test `sdk/src` |
| `explicit_parent_fields_and_descriptor_parent` | `Connection` has `env: Arc<Environment>` and `handle: DbcId`; `Statement` has `connection: Arc<Connection>` and `handle: StmtId`; `Connection::env` and `Statement::connection` are `pub(crate)`; `DescriptorParent` is `pub(crate)` with `Statement(StmtId)` and `Connection(Arc<Connection>)`, no `Copy`, manual `PartialEq`/`Eq`/`Hash`, and `statement()`/`connection()`; `Descriptor::explicit` takes `Arc<Connection>`; `Descriptor::parent` is `pub(crate)`; `DescriptorParent` is not publicly re-exported from `handles` |
| `weak_child_maps_and_parent_token_cleanup` | `Environment.connections` is `Mutex<HashMap<usize, Weak<Connection>>>`; `Connection.statements` is `Mutex<HashMap<usize, Weak<Statement>>>`; `Connection.descriptors` stays `HashSet<usize>`; `Environment::connections` and `Connection::statements` are `pub(crate)`; `restore_connections_on` and `set_cursor_name_by_length` upgrade `Weak` and have no look-up calls |
| `ffi_extractor_and_no_domain_registry_lookups` | `ffi/common.rs` defines `DescCtx::resolve`; `StmtCtx::resolve`/`DbcCtx::resolve`/`DescCtx::resolve` each call one typed `get_*`; `get_stmt_and_dbc` is absent from non-test `sdk/src`; the guard finds zero look-ups outside `registry.rs`, the three `resolve`s, `guard_with_handle`, and `ffi/trace.rs`; `ffi/connection.rs` and `ffi/diagnostics.rs` have zero look-ups; `finish_connection_error`/`resolve_env` have zero look-ups |
| `narrowed_visibility_and_module_docs` | `install_sidecar`, `sidecar_handle`, `run_handshake`, `Connection::env`, `Statement::connection`, `Descriptor::parent`, `DescriptorParent`, `Environment::connections`, `Connection::statements` are `pub(crate)`; the leading `//!` doc of `sidecar.rs` mentions `SidecarClient` and `SidecarConnector`; the leading `//!` doc of `handles/mod.rs` mentions `Weak` and `parent` |
| `fake_seam_and_named_tests_present` | `FakeSidecarClient`/`FakeSidecarConnector` are defined and implement the traits in test code only (absent from non-test `sdk/src`); all 14 named `fn`s exist in `sdk/src` |

The test does not pin private helper names beyond those listed, the registry
map key, `HandleObject` variants, or the exact internal shape of the fake
client. `test-harness/tests/handle_encapsulation.rs` is amended in the same
fixture commit for ADR 0024: `DescriptorParent::Connection(Arc<Connection>)`,
`Connection`/`Statement` explicit parent and `handle` fields,
`Descriptor::explicit(Arc<Connection>)`, `get_stmt_and_dbc` removed, and
`DescriptorParent` no longer publicly re-exported; the existing newtype,
encapsulation, and intent-method assertions stay.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binaries after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `sidecar_client_trait_is_object_safe_and_complete` | host-only tooling | red: `SidecarClient` trait and `impl SidecarClient for Sidecar` are absent; `run_handshake` takes `&Sidecar` | **green** |
| `sidecar_connector_and_environment_injection` | host-only tooling | red: `SidecarConnector`/`GrpcSidecarConnector`/`Environment.connector`/`with_connector`/`establish_with_plan`/`connect_sidecar`/`alloc_env_with_connector` are absent; `connect_plan` is present | **green** |
| `explicit_parent_fields_and_descriptor_parent` | host-only tooling | red: `Connection.env` is `EnvId` without `handle`, `Statement.connection` is `DbcId` without `handle`, `DescriptorParent` is `Copy` with `Connection(DbcId)` and publicly re-exported, `Descriptor::explicit` takes `DbcId` | **green** |
| `weak_child_maps_and_parent_token_cleanup` | host-only tooling | red: `Environment.connections`/`Connection.statements` are `HashSet<usize>`, accessors are `pub`, and `restore_connections_on`/`set_cursor_name_by_length` call `get_dbc`/`get_stmt` | **green** |
| `ffi_extractor_and_no_domain_registry_lookups` | host-only tooling | red: `get_stmt_and_dbc` exists and is called, `DescCtx` is absent, and production look-ups remain across `sdk/src/odbc` | **green** |
| `narrowed_visibility_and_module_docs` | host-only tooling | red: the listed methods/types are `pub` and the module docs do not describe the seam | **green** |
| `fake_seam_and_named_tests_present` | host-only tooling | red: the fake client/connector and the 14 named tests are absent | **green** |
| `handle_encapsulation` (amended) | host-only tooling | red on the amended assertions: `DescriptorParent` re-export, `DbcId`/`EnvId` parent fields, `Descriptor::explicit(DbcId)`, `get_stmt_and_dbc` in the registry list | **green** |

## Conflicts / deviations from ADR

- **Stale ADR anchors (adaptations).** The current tree has the S1 `StmtState`
  and P1/P2 `StmtCtx`/`DbcCtx` extractors, the handle/wire newtypes, per-driver
  `Session`s, the single `SidecarCapabilities` struct, the 5-argument `notify`,
  the split `ffi/statement/` modules, and `ffi/trace.rs`. The spec adapts the
  trait surface, `establish_with_plan` return type, and the boundary-wrapper
  allow-list to the current tree; the ADR decisions (object-safe seam,
  connector injection, explicit parents, weak child maps, registry narrowing,
  removal criterion) are unchanged.
- **No ODBC reference conflict.** This is a tooling contract with no ODBC
  reference page, capture, or baseline.
- **Line budget.** Five grandfathered files are at or above 3000 lines; the
  implementation must not grow them. `sidecar.rs` (2779) and
  `ffi/statement/mod.rs` (2837) have limited headroom; new helpers/tests should
  go in new modules or small files where possible.
- **Perf crate outside the gate.** `gate.ps1` skips `flex-odbc-perf`; run
  `cargo build -q -p flex-odbc-perf` and
  `cargo test -q -p flex-odbc-perf -- --test-threads=1` explicitly if
  `tools/perf/src/local.rs` is touched.
