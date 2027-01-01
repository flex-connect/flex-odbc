# 0023 — Typed server SDK router and capability-split backend traits

- **Status:** Proposed
- **Implementation:** implemented — `crates/flex-odbc-server/src/router.rs`, `crates/flex-odbc-server/src/capability.rs`
- **Date:** 2026-12-18
- **Deciders:** project owner (direction), task architect (design)
- **Related:** ADR 0002 (per-environment serialization and cancel), ADR 0007 (gRPC transport, decision 2 and §4a), ADR 0008 (gRPC auth), ADR 0012 (attribute pass-through), ADR 0015 (sample implementations and conformance tiers, §4 and §6), ADR 0018 (sample connection seam), ADR 0019 (enumeration), ADR 0021 (sidecar launch, decision 7), `docs/architecture/agreed-findings.md` G8-11 / S5, `crates/flex-odbc-server`, `crates/flex-odbc-proto`, the three samples, `docs/sidecar-guide.md` §12, `docs/grpc-deployment.md` §Server side, `docs/deferred/open.md`
- **Amends:** ADR 0015 §6 (the sample's `SidecarBackend` is the implementer surface; the protocol adapter and controller stay as they are). ADR 0007 decision 2 is unchanged: the server SDK still receives a decoded `Request` and returns a decoded `Response` at the `SessionHandler` boundary, and the typed Router is an additional surface on that boundary. The wire protocol, the envelope, and the transport are unchanged; the amendment adds a typed dispatch layer and capability-split traits to the server SDK and replaces the Rust sample's kitchen-sink `Backend` trait and hand-written router.
- **Wire impact:** none. No proto field, no capability bit, no `PROTOCOL_VERSION` bump. The `Request`/`Response` envelope and the generated `Operation` enum are unchanged; the typed Router is a server-side dispatch layer over the existing envelope.
- **Grill:** required — [notes](grill-notes/0023-server-sdk-router-grill-notes.md)

## Context

The Rust server SDK `crates/flex-odbc-server` is envelope-only. Its application
surface is `SessionHandler` (`crates/flex-odbc-server/src/session.rs:45`):
`call(&mut self, request: Request, token: CancelToken) -> SessionReply`
(`:51`), `connected_count` (`:55`), and `close` (`:60`); `SessionFactory`
(`:65`) creates one session per accepted channel (`:67` `type Session`, `:71`
`create`). `SessionReply` (`:13`) carries the response and the `close` flag;
`CancelToken` (`:29`) is the per-call cooperative cancellation token;
`DynSessionFactory` (`:504`) is the boxed factory alias. The public re-exports
are `crates/flex-odbc-server/src/lib.rs:43-54`, and the crate warns on missing
docs (`:32`).

The SDK owns the transport and envelope concerns: TLS, bearer-token and/or
mutual-TLS authentication, the authorization decision point
(`crates/flex-odbc-server/src/authorization.rs:135` `governed_operation`,
`:148` `request_context`; `service.rs:110-126` authorization),
cancel interception (`service.rs:85-87`), the one-hello-per-channel rule
(`:90-95`), the exempt-body classification (`:99-108`: `Hello`, `FreeStmt`,
`Disconnect`, `FreeConnect`, `FreeEnv`), the one-data-request slot, deadlines,
the reply shape (`:274-286`), and the SDK-generated error replies (`:291-354`).
`service.rs:61` is `dispatch`. The `ServerConfig` (`config.rs:201`) carries
`advertise_cancel` (`:219`), and `service.rs:198-200` writes
`HelloResponse.supports_cancel` from it. `server.rs:30` is `BoundServer`, `:42`
`bind`, and `:177` `serve_blocking`. The generated `Operation` enum
(`crates/flex-odbc-proto/build.rs:101` `generate_operation_enum`, `:129`
`pub enum Operation`) has one variant per `Request.body` entry (34), with 23
governed and 11 exempt entries (`:4-28`, `:31-43`); `Operation::of` (`:137`),
`governed` (`:148`), and `as_str` (`:160`) drive authorization and audit.
`proto/driver.proto:26-75` is `Request.body`, `:82-93` `Response.body`, and
`:112-131` `HelloResponse`.

The application surface is the problem (G8-11 / S5):

- **Kitchen-sink `Backend` trait.** `samples/rust-sample/src/backend/mod.rs:22`
  `trait Backend` has **36 methods** (28 required, 8 with defaults):
  `set_cancel` (`:25`), `alloc_env` (`:28`), `free_env` (`:33`),
  `set_env_attr` (`:36`), `alloc_connect` (`:39`), `connect` (`:44`),
  `disconnect` (`:52`), `free_connect` (`:55`), `refresh_auth` (`:59`),
  `prepare` (`:69`), `describe_param` (`:72`), `exec_direct` (`:81`),
  `exec_direct_with` (`:103`), `execute` (`:116`), `execute_with` (`:127`),
  `more_results` (`:139`), `fetch` (`:147`), `fetch_at` (`:154`), `set_pos`
  (`:167`), `get_tables` (`:178`), `get_columns` (`:188`), `get_primary_keys`
  (`:198`), `get_statistics` (`:208`), `get_special_columns` (`:218`),
  `get_procedures` (`:228`), `get_procedure_columns` (`:238`),
  `get_table_privileges` (`:248`), `get_column_privileges` (`:258`),
  `get_foreign_keys` (`:268`), `free_stmt` (`:277`), `free_cursor` (`:282`),
  `set_attribute` (`:286`), `get_attribute` (`:295`),
  `set_connection_attribute` (`:304`), `get_connection_attribute` (`:312`),
  `get_info` (`:316`). The defaults are `set_cancel` (no-op), `alloc_env`
  (success), `free_env` (no-op), `refresh_auth` (`HY000`),
  `exec_direct`/`execute`/`fetch` (delegate to the `_with`/`_at` forms), and
  `set_pos` (`HYC00`). A backend that supports only a subset must still
  implement or inherit defaults for the whole surface; the finding's "~30
  methods, defaults returning `HYC00`" is imprecise (only `set_pos` returns
  `HYC00`; the rest are required or delegate).
- **Hand-written router.** `samples/rust-sample/src/controller/mod.rs:37`
  `RequestRouter::route` has a **34-arm** `request::Body` match (`:72-379`),
  one per `Request.body` variant (`proto/driver.proto:26-75`). It re-implements
  envelope-level decisions the SDK already owns or should own: protocol version
  (`:45-56`), missing body (`:58-69`), `hello` (`:73-81`), `free_env` close
  (`:83-86`), `auth_config` (`:91-99`), `enumerate` (`:167-169`), and `cancel`
  (`:373-378`). The `Enumerate` arm returns an `OperationResponse` failure
  (`HYC00`) instead of the matching `EnumerateResponse` body shape; it is
  reachable only if a client sends `Enumerate` despite the sample advertising
  `supports_enumeration: false`. The `cancel` arm returns
  `accepted: false, success: false, sql_state: "HYC00"`
  (`view/response_factory.rs:304-316`, "the sidecar does not support
  cancellation"). The `hello` arm advertises `supports_set_pos: true`
  (`response_factory.rs:242`) although `CsvBackend` does not implement
  `set_pos`; `UNIMPLEMENTED_FUNCTIONS` (`response_factory.rs:13-28`) has 14
  entries. `CsvBackend::free_env` (`backend/csv_backend.rs:248`) clears the
  tokens and is idempotent; `CsvBackend::connected_count` (`:95`) reports the
  connected count. The sample's gRPC wiring is `grpc.rs:239` `CsvSession`,
  `:253` `SessionHandler` impl, `:268` `CsvSessionFactory`, `:292`
  `SessionFactory` impl.
- **Three copies.** The C# sample mirrors the surface in
  `samples/csharp-sample/src/Backend/ISidecarBackend.cs:8` (33 methods + 4
  properties) and `Controller/RequestRouter.cs:9` (`:15` `Route`, 34 arms,
  `:30-393`, `:102-105` `Enumerate` `HYC00`); the Java sample mirrors it in
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/backend/SidecarBackend.java:19`
  (36 operation names with overloads, including `enumerate` at `:289`) and
  `controller/RequestRouter.java:24` (`:28` `route`, 34 arms plus
  `BODY_NOT_SET`, `:45-427`, `:116-124` `Enumerate`). The Java sample also
  carries the ADR 0018 seam through `controller/SessionBackend.java`.
- **Docs.** `docs/sidecar-guide.md` §12 (`:1198-1287`) documents the layering
  (`:1200-1206`), the Rust sample (`:1221-1227`), the `flex-odbc-server`
  surface (`:1229-1241`), the C#/Java samples (`:1243-1251`), the `Backend`
  surface list (`:1258-1266`), the add-a-backend steps (`:1268-1282`), and the
  SDK guide link (`:1284-1287`). `docs/grpc-deployment.md` §Server side
  (`:449-490`) documents the Rust server SDK (`:451-453`), the flags
  (`:455-462`), the listener (`:478-483`), and the idle policy (`:485-489`).

The finding's anchors are partly stale: it cites
`crates/flex-odbc-server/src/session.rs:42` for `SessionHandler`; the current
tree has it at `:45`. The finding's `samples/rust-sample/src/backend/mod.rs:22`
and `samples/rust-sample/src/controller/mod.rs:73-373` are still current, and
the "~30 methods" / "~40-arm" counts are approximate (36 methods, 34 arms).

The design tension: the SDK is deliberately envelope-only and must stay so
(no ODBC semantics, no connection/statement state), yet the application must
write a full `request::Body` match and a full backend trait to serve a single
operation. The typed Router and capability-split traits move the envelope
dispatch into the SDK and let an application implement only the capabilities
it supports, without changing the wire protocol or the transport.

## Decision

### 1. Capability-split traits in `crates/flex-odbc-server`

Replace the kitchen-sink `Backend` trait with cohesive capability traits in
the server SDK. Every trait is object-safe (`&mut self` methods, no generic
methods), `Send + 'static`, and stored by the Router as `Box<dyn Trait>`. The
methods take the typed proto request message (the same message the envelope
carries) and return the typed proto response message; the `_with`/`_at`
duplicates and `set_cancel` disappear because the full request carries the
static-cursor/bookmark fields and the per-call `CancelToken` is passed to the
methods that can scan.

**Required capabilities** (the Router builder requires them):

```rust
/// Environment lifecycle and attributes.
pub trait EnvironmentBackend: Send + 'static {
    fn alloc_env(&mut self) -> OperationResponse;
    /// Called on the `free_env` request and again from `SessionHandler::close`;
    /// must be idempotent.
    fn free_env(&mut self);
    fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse;
}

/// Connection lifecycle and authentication.
pub trait ConnectionBackend: Send + 'static {
    fn alloc_connect(&mut self) -> OperationResponse;
    fn connect(&mut self, request: ConnectRequest) -> OperationResponse;
    fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse;
    fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse;
    /// Connections currently connected; the idle watcher treats a nonzero
    /// count as activity (ADR 0021 decision 7). Required: every backend
    /// reports it.
    fn connected_count(&self) -> usize;
}

/// Statement lifecycle and execution.
pub trait StatementBackend: Send + 'static {
    fn prepare(&mut self, request: PrepareRequest, cancel: &CancelToken) -> OperationResponse;
    fn execute(&mut self, request: ExecuteRequest, cancel: &CancelToken) -> OperationResponse;
    fn exec_direct(&mut self, request: ExecDirectRequest, cancel: &CancelToken) -> OperationResponse;
    fn fetch(&mut self, request: FetchRequest, cancel: &CancelToken) -> OperationResponse;
    fn free_stmt(&mut self, request: FreeStmtRequest) -> OperationResponse;
    fn free_cursor(&mut self, request: FreeCursorRequest) -> OperationResponse;
    fn more_results(&mut self, request: MoreResultsRequest, cancel: &CancelToken) -> OperationResponse;
    fn describe_param(&mut self, request: DescribeParamRequest) -> DescribeParamResponse;
}
```

**Optional capabilities** (registered with the builder; absent means the
operation answers `HYC00` in the matching response shape and its capability
bit is false):

```rust
/// Catalog enumeration.
pub trait CatalogBackend: Send + 'static {
    fn get_tables(&mut self, request: GetTablesRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_columns(&mut self, request: GetColumnsRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_primary_keys(&mut self, request: GetPrimaryKeysRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_foreign_keys(&mut self, request: GetForeignKeysRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_statistics(&mut self, request: GetStatisticsRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_procedures(&mut self, request: GetProceduresRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_procedure_columns(&mut self, request: GetProcedureColumnsRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_table_privileges(&mut self, request: GetTablePrivilegesRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_column_privileges(&mut self, request: GetColumnPrivilegesRequest, cancel: &CancelToken) -> OperationResponse;
    fn get_special_columns(&mut self, request: GetSpecialColumnsRequest, cancel: &CancelToken) -> OperationResponse;
}

/// Forwarded attribute pass-through (ADR 0012).
pub trait AttributeBackend: Send + 'static {
    fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
    fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
}

/// Backend-specific connection information (SQLGetInfo).
pub trait InfoBackend: Send + 'static {
    fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse;
}

/// Positioned update/delete/refresh on a static snapshot (ADR 0010).
pub trait SetPosBackend: Send + 'static {
    fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse;
}

/// Mid-session access-token refresh (ADR 0009).
pub trait AuthRefreshBackend: Send + 'static {
    fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse;
}

/// Database/schema enumeration (ADR 0019).
pub trait EnumerationBackend: Send + 'static {
    fn enumerate(&mut self, request: EnumerateRequest) -> EnumerateResponse;
}

/// Pre-connect auth configuration exchange (ADR 0009).
pub trait AuthConfigBackend: Send + 'static {
    fn auth_config(&mut self, request: AuthConfigRequest) -> AuthConfigResponse;
}
```

- **Required vs optional.** Environment, connection, and statement lifecycle
  are required: every sidecar serves them. Catalog, attributes, info,
  `set_pos`, `refresh_auth`, `enumerate`, and `auth_config` are optional; a
  backend that does not support one omits it and the Router answers `HYC00`
  for that operation (ADR 0015 §6: an unimplemented function is `HYC00`, never
  `IM001` for a backend gap; §4's harness skip accepts either `HYC00` or
  `IM001`). The `HYC00` reply uses the operation's matching response body
  shape and names the operation in `error_message`. The absent-capability
  `HYC00` is unconditional: the Router does not know the connection state, so
  a backend that wants the `08003` connection-state gate implements the
  capability trait and returns `08003` itself (the sample implements
  `CatalogBackend`/`AttributeBackend`/`InfoBackend`, so its `08003` gate is
  unchanged).
- **Declared gaps.** The Router derives the ODBC function names for absent
  optional capabilities into `HelloResponse.unimplemented_functions`:
  `CatalogBackend` → the 10 catalog functions (`SQLTables`, `SQLColumns`,
  `SQLPrimaryKeys`, `SQLForeignKeys`, `SQLStatistics`, `SQLProcedures`,
  `SQLProcedureColumns`, `SQLTablePrivileges`, `SQLColumnPrivileges`,
  `SQLSpecialColumns`), `AttributeBackend` → the 4 attribute functions
  (`SQLSetStmtAttr`, `SQLGetStmtAttr`, `SQLSetConnectAttr`,
  `SQLGetConnectAttr`), `InfoBackend` → `SQLGetInfo`, and `SetPosBackend` →
  `SQLSetPos`. The derived names are merged with
  `Capabilities.unimplemented_functions` and deduplicated. `AuthRefreshBackend`,
  `EnumerationBackend`, and `AuthConfigBackend` are capability-bit-gated and
  have no ODBC function name. This satisfies the harness rule that an
  undeclared `HYC00` fails.
- **Composition.** The Router stores each capability as a trait object. One
  backend type can fill several slots through the SDK's `Shared<B>` adapter:
  `Shared<B>(Arc<Mutex<B>>)` is `Clone` and implements each capability trait
  `B` implements, delegating under the lock. The application builds one
  `Shared<B>` and clones it into the slots it supports; a capability `B` does
  not implement cannot be passed to that slot (compile-time enforcement). An
  application may also implement the traits on separate objects. The lock is
  uncontended because the SDK runs one call at a time per session. `Shared<B>`
  recovers from mutex poisoning like `session::lock`
  (`unwrap_or_else(|poisoned| poisoned.into_inner())`); it is not re-entrant,
  and the application must not clone it outside the Router or hold the lock
  across calls.
- **Cancellation.** The Router passes the call's `&CancelToken` to the
  statement and catalog methods that can scan; a backend clones it into its
  work and checks `is_cancelled` between rows. The SDK's cancel interception
  (`HY008` on the cancelled call) is unchanged.
- **Connected count.** `ConnectionBackend::connected_count` is required (no
  default) and replaces the sample's `connected_count`; the Router's
  `SessionHandler::connected_count` delegates to it so the idle watcher keeps
  the ADR 0021 decision 7 behavior.
- **Close.** The Router's `SessionHandler::close` calls
  `EnvironmentBackend::free_env`; the application releases its state there.
  `free_env` is also called on the `free_env` request, so it must be
  idempotent (the current sample's `free_env` clears tokens and is
  idempotent).

### 2. The typed `Router` in `crates/flex-odbc-server`

Add a `Router` struct to the server SDK that owns the registered capability
implementations and implements `SessionHandler`. The application no longer
writes a `request::Body` match.

```rust
/// The application's hello capabilities and declared gaps.
pub struct Capabilities {
    pub implementation: String,
    pub unimplemented_functions: Vec<String>,
    pub supports_auth_material: bool,
    pub supports_static_cursor: bool,
    pub supports_bookmarks: bool,
    pub supports_output_parameters: bool,
    pub supports_integrated_auth: bool,
    pub supports_certificate_auth: bool,
    pub supports_wide_decimal: bool,
    /// Used for direct `SessionHandler` callers; the gRPC path overwrites it
    /// from `ServerConfig.advertise_cancel`.
    pub supports_cancel: bool,
}

/// Error returned by `RouterBuilder::build` and a `Router` constructor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterError {
    /// A required capability was not registered.
    MissingCapability(&'static str),
}
// `RouterError` implements `std::fmt::Display` and `std::error::Error`.

pub struct RouterBuilder { /* capabilities, required and optional slots */ }

impl RouterBuilder {
    pub fn new(capabilities: Capabilities) -> Self;
    pub fn environment(self, backend: impl EnvironmentBackend) -> Self;
    pub fn connection(self, backend: impl ConnectionBackend) -> Self;
    pub fn statement(self, backend: impl StatementBackend) -> Self;
    pub fn catalog(self, backend: impl CatalogBackend) -> Self;
    pub fn attributes(self, backend: impl AttributeBackend) -> Self;
    pub fn info(self, backend: impl InfoBackend) -> Self;
    pub fn set_pos(self, backend: impl SetPosBackend) -> Self;
    pub fn auth_refresh(self, backend: impl AuthRefreshBackend) -> Self;
    pub fn enumeration(self, backend: impl EnumerationBackend) -> Self;
    pub fn auth_config(self, backend: impl AuthConfigBackend) -> Self;
    /// Fails with the missing required capability name.
    pub fn build(self) -> Result<Router, RouterError>;
}

pub struct Router { /* capability trait objects, Capabilities */ }

impl SessionHandler for Router {
    fn call(&mut self, request: Request, token: CancelToken) -> SessionReply;
    fn connected_count(&self) -> usize;
    fn close(&mut self);
}

/// Wraps a Router constructor as a `SessionFactory`.
pub struct RouterSessionFactory<F> { /* F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static */ }
```

- **Envelope-level decisions.** The Router owns the envelope decisions that
  are not transport-level: protocol version (`08001`, close), missing body
  (`08001`, close), `hello` (build `HelloResponse` from `Capabilities` and the
  registered optional capabilities), `auth_config` (call the registered
  `AuthConfigBackend`; absent → `HYC00` in the `AuthConfigResponse` shape),
  `refresh_auth` (call the registered `AuthRefreshBackend`; absent → `HYC00`
  in the `RefreshAuthResponse` shape), `enumerate` (call the registered
  `EnumerationBackend`; absent → `EnumerateResponse { supported: false,
  success: false, sql_state: "", error_message: "", ... }`, the normal "not
  offered" answer per ADR 0019 §2/§4 that the host maps to Unsupported; no
  `HYC00` error), `free_env` (call `EnvironmentBackend::free_env`, reply
  success with `close: true`), and `cancel` (the SDK intercepts cancel on the
  gRPC path, `service.rs:85-87` and `:214-231`, answering `accepted: true,
  success: true`; for direct `SessionHandler` callers the Router answers the
  sample's existing refusal, `accepted: false, success: false, sql_state:
  "HYC00"`, `response_factory.rs:304-316`). The Router's cancel arm does not
  check `Capabilities.supports_cancel`. The SDK's `service.rs` keeps its
  transport-level checks and is authoritative for protocol version
  (`:62-64`, `FailedPrecondition`) and, with a policy, missing body
  (`:111-114`, `InvalidArgument`) before authorization; the Router's
  protocol-version and missing-body `08001` replies are for direct
  `SessionHandler` callers (and missing body on gRPC only when no policy is
  configured). `08001` is the wire rule's / ADR 0007 §3's channel,
  authentication, protocol, or malformed-reply failure state, matching the
  sample's existing behavior. `service.rs` also keeps hello-once, cancel
  interception, authorization, deadlines, the one-data-request slot, and the
  SDK-generated error replies.
- **Typed dispatch.** The Router matches exhaustively on `request::Body` and
  calls the matching capability method, wrapping the result in the matching
  `Response.body` variant (`Operation`, `DescribeParam`, `GetInfo`,
  `Attribute`, `AuthConfig`, `RefreshAuth`, `Enumerate`, `Hello`, `Cancel`)
  and echoing `request_id` and `protocol_version`. The exhaustive match is the
  drift guard: a new `Request.body` variant in `proto/driver.proto` is a
  compile error in the SDK until the Router handles it. The Router does not
  authorize and does not call `Operation::of` for authorization;
  `service.rs`/`authorization.rs` keep the authorization context and audit.
  The generated `Operation` enum is unchanged and remains the authorization
  classification.
- **Attribute scope.** The Router validates `SetAttributeRequest.scope` /
  `GetAttributeRequest.scope` before the absent-`AttributeBackend` check:
  `Statement` calls the statement attribute methods, `Connection` calls the
  connection attribute methods, and any other scope answers `HY092` in the
  `AttributeResponse` shape regardless of whether `AttributeBackend` is
  registered. `HY092` is the sample's existing behavior for a malformed scope
  (not reference-derived: the reference defines `HY092` as an invalid
  attribute/option identifier, and the wire rule treats a malformed value as
  `HY000`); the typed Router preserves it in stage 1.
- **Hello derivation.** The Router fills the operation-backed capability bits
  from the registered optional capabilities: `supports_set_pos` from
  `SetPosBackend`, `supports_auth_refresh` from `AuthRefreshBackend`,
  `supports_enumeration` from `EnumerationBackend`, and `supports_auth_config`
  from `AuthConfigBackend`. The complete `Capabilities`-to-`HelloResponse`
  mapping is: `version = PROTOCOL_VERSION` (the SDK constant; `Capabilities`
  has no version field), `implementation = Capabilities.implementation`,
  `supports_cancel = Capabilities.supports_cancel` (overwritten by
  `service.rs:198-200` from `ServerConfig.advertise_cancel` on gRPC),
  `supports_auth_material`, `supports_static_cursor`, `supports_bookmarks`,
  `supports_output_parameters`, `supports_integrated_auth`,
  `supports_certificate_auth`, and `supports_wide_decimal` from the matching
  `Capabilities` fields, `supports_auth_config`, `supports_auth_refresh`,
  `supports_set_pos`, and `supports_enumeration` from the registered optional
  capabilities, and `unimplemented_functions` from
  `Capabilities.unimplemented_functions` merged with the derived absent-
  capability names. The behavior bits and `unimplemented_functions` are
  unverified application declarations (the SDK cannot verify them; the
  application owns them). `supports_cancel` is only the hello advertisement;
  the Router's cancel arm does not check it. An application cannot advertise
  an operation-backed capability it did not register.
- **Factory.** `Router` implements `SessionHandler`, so the existing
  `bind(config, factory)` and `serve_blocking` entry points are unchanged. An
  application's `SessionFactory::create` may return `Router` directly, or use
  `RouterSessionFactory` to wrap a `Router` constructor
  (`F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static`);
  `SessionFactory::create` maps `RouterError` to `String` via `to_string()`.
  One Router is created per channel; no state is shared across channels.

### 3. Public SDK change, versioning and compatibility

- **Additive change.** `crates/flex-odbc-server` is `publish = false`
  (`Cargo.toml:7`) and follows the workspace version, but it is the documented
  public server SDK (`docs/sidecar-guide.md` §12, `docs/grpc-deployment.md`
  §Server side, `crates/flex-odbc-server/src/lib.rs`). The change adds the
  capability traits, `Router`, `RouterBuilder`, `Capabilities`, `Shared<B>`,
  `RouterError`, and `RouterSessionFactory`. The existing surface
  (`SessionHandler`, `SessionFactory`, `SessionReply`, `CancelToken`,
  `ServerConfig`, `TlsIdentity`, `AuthToken`, `AuthorizationPolicy`,
  `RequestContext`, `Decision`, `AuthMethod`, `bind`, `BoundServer`,
  `serve_blocking`) is unchanged. No breaking change in stage 1.
- **Versioning policy.** The crate follows the workspace version; additive
  changes are minor, breaking changes are major. Because `publish = false`,
  there is no crates.io semver contract, but the documented public surface is
  treated as a compatibility promise for in-tree and out-of-tree sidecars:
  additive first, a deprecation window of one release, and removal only with
  an owner decision. New public items carry docs (`#![warn(missing_docs)]`).
- **Compatibility shim.** `Router` implements `SessionHandler`, so an existing
  `SessionFactory` can return a `Router` and an existing `SessionHandler`
  keeps working unchanged. `RouterSessionFactory` wraps a `Router`
  constructor into a `SessionFactory`. The old surface is the low-level
  extension point and stays; no adapter is needed for it. The cost is that
  the SDK carries both surfaces (`SessionHandler`/`SessionFactory` and the
  typed Router) and `Router` must keep implementing `SessionHandler` as the
  low-level contract.
- **C# and Java server SDKs.** The C# and Java samples implement their own
  server SDKs (`samples/csharp-sample/src/Server/`,
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/`) and their
  own `ISidecarBackend`/`SidecarBackend` + `RequestRouter`. They are not
  published crates. Stage 1 is the Rust SDK and the Rust sample; the C# and
  Java samples mirror the capability split in follow-up tasks (stage 2), or
  stay sample-local if the owner decides. Their wire behavior is unchanged.
- **Wire protocol unchanged.** No proto field, no capability bit, no
  `PROTOCOL_VERSION` bump. The `Request`/`Response` envelope and the generated
  `Operation` enum are unchanged; the typed Router is server-side only and the
  host is untouched.

### 4. Envelope-only server SDK

- The SDK stays envelope-only: no ODBC semantics, no connection/statement
  state, no SQL parsing, no result-set policy. The typed Router is a typed
  dispatch layer over the envelope: it maps each `Request.body` variant to a
  capability trait method and wraps the result in the matching `Response.body`
  variant. It does not change the gRPC transport, the `Request`/`Response`
  envelope, the session lifecycle, or the wire protocol.
- **SDK owns:** transport (TLS, gRPC), authentication, authorization
  (`AuthorizationPolicy`, `RequestContext`, `Operation` in
  `service.rs`/`authorization.rs`; the Router does not authorize), cancel
  interception (`HY008`), session lifecycle (one session per channel,
  exactly-once close, idle close, connected count), envelope validation
  (protocol version, missing body, hello-once), deadlines (`call_timeout`),
  the one-data-request slot, the reply shape for SDK-generated errors (`42000`,
  `HY010`, `HYT00`, `HY008`), and typed dispatch. The server's `call_timeout`
  reply is `HYT00`; the host maps connection-timeout deadlines to `HYT01`
  (`sdk/src/odbc/response.rs:33`), and the server SDK does not generate
  `HYT01`.
- **Application owns:** connection/statement state, ODBC semantics, SQL
  execution, result construction, capability advertisement (`Capabilities`),
  and the capability implementations.
- The Router holds the application's capability implementations for one
  session; it owns no connection or statement state of its own. The SDK's
  `SessionFactory` creates one Router per channel; no cross-channel sharing.

### 5. Migration path

- **Stage 1 — implementation follow-up.** Add the capability traits, `Router`,
  `RouterBuilder`, `Capabilities`, `Shared<B>`, `RouterError`, and
  `RouterSessionFactory` to `crates/flex-odbc-server`; keep
  `SessionHandler`/`SessionFactory` unchanged. Add SDK unit tests: typed
  dispatch for every `Request.body` variant, envelope-level decisions
  (protocol version, missing body, hello, auth_config, refresh_auth,
  enumerate, free_env close, cancel), capability derivation, `HYC00` for a
  missing optional capability in the matching response shape, object safety,
  `Shared<B>` sharing, poisoning and re-entrancy, the compatibility adapter,
  the exhaustive-match drift guard, `connected_count` delegation and the
  ADR 0021 idle-watcher behavior, `Router::close`/`free_env` idempotency, and
  the direct-call cancel refusal. Migrate the Rust sample: replace `Backend`
  and `RequestRouter` with the capability traits and `Router`. The sample's
  trait mapping is: the hardcoded `auth_config` moves into an
  `AuthConfigBackend` implementation returning `ResponseFactory::auth_config()`;
  `CsvBackend::refresh_auth` implements `AuthRefreshBackend`; `CsvBackend`'s
  catalog, attribute, and info methods implement
  `CatalogBackend`/`AttributeBackend`/`InfoBackend`; `CsvBackend` does not
  implement `SetPosBackend` or `EnumerationBackend`. Two intentional behavior
  changes follow: (1) the sample does not register `SetPosBackend`, so
  `supports_set_pos` becomes false and `SQLSetPos` is derived into
  `unimplemented_functions`, correcting a false advertisement (the sample's
  hello test is updated; the wire protocol is unchanged, and the sample's
  hello capability bits change only where it advertised an unimplemented
  capability; if the owner wants to keep the bit, the sample implements
  `SetPosBackend`); (2) the sample's `Enumerate` arm returns the
  `EnumerateResponse` shape, fixing the current `OperationResponse` shape
  mismatch (the test is updated). The sample's direct-call cancel refusal is
  preserved. Update `docs/sidecar-guide.md` §12 (`:1198-1287`) and
  `docs/grpc-deployment.md` §Server side (`:449-490`).
- **Stage 2 — follow-up.** Migrate the C# and Java samples to the
  capability-split surface (or decide they stay sample-local); update their
  docs and tests.
- **Removal criterion.** The Rust sample's `Backend` trait and `RequestRouter`
  are removed in the stage 1 sample migration. The C#/Java
  `ISidecarBackend`/`SidecarBackend` and routers are removed when those
  samples migrate (stage 2). The SDK's `SessionHandler`/`SessionFactory`
  surface is not removed: it is the permanent low-level extension point the
  Router implements unless a future ADR deprecates it.
- **Test corpus.** SDK unit tests (typed dispatch, envelope decisions,
  capability derivation, `HYC00`, object safety, `Shared<B>` sharing,
  poisoning and re-entrancy, compatibility adapter, exhaustive match,
  `connected_count`/idle watcher, `close`/`free_env` idempotency, direct-call
  cancel refusal); Rust sample tests (the existing `grpc.rs` and controller
  tests migrate to the Router with the same behavior, except the two
  intentional changes above); the existing gRPC conformance tiers stay green
  (no wire change); C#/Java tests unchanged in stage 1.
- **Docs updates.** `docs/sidecar-guide.md` §12, `docs/grpc-deployment.md`
  §Server side, and the amended ADR 0015 §6 (ADR 0007 decision 2 is
  unchanged).

### 6. Relationship to existing ADRs

- **ADR 0015 §6 (amended).** The sample's `SidecarBackend` is no longer the
  only implementer surface: the Rust sample implements the SDK's
  capability-split traits and serves through the typed Router. The sample
  keeps its model/data/view layers; the protocol adapter and controller are
  replaced by the SDK's Router. The ADR 0015 §6 rule (unimplemented functions
  return `HYC00`, never `IM001`) is preserved: a missing optional capability
  answers `HYC00`; §4's harness skip accepts either `HYC00` or `IM001`.
- **ADR 0007 decision 2 (unchanged).** The server SDK still receives a decoded
  `Request` and returns a decoded `Response` at the `SessionHandler` boundary;
  the typed Router is an additional SDK surface on top of that boundary, not a
  new transport or envelope. The wire protocol and `PROTOCOL_VERSION` are
  unchanged.
- **Unaffected.** ADR 0002 (cancel interception), ADR 0008 (auth), ADR 0012
  (attribute pass-through), ADR 0018 (sample connection seam), ADR 0019
  (enumeration), and ADR 0021 (sidecar launch, decision 7) are unaffected; the
  typed Router preserves their behavior (`auth_config`/`refresh_auth`,
  attribute scope, the Java sample's `SessionBackend` seam, the enumeration
  `supported: false` answer, and the idle policy's connected count).
- **Generated `Operation` enum.** The enum from `11-server-operation-enum` is
  unchanged and remains the authorization classification; the Router does not
  use it for authorization, and the Router's exhaustive `request::Body` match
  is the dispatch drift guard.

## Consequences

- The SDK gains a typed Router and capability-split traits; an application
  implements only the capabilities it supports, and a missing optional
  capability answers `HYC00` and omits its capability bit.
- The Rust sample loses its kitchen-sink `Backend` trait and 34-arm router;
  its backend implements the capability traits (through `Shared<B>` or
  separate objects) and the SDK owns the envelope dispatch.
- The C# and Java samples keep their current routers until stage 2; the wire
  protocol and behavior are unchanged.
- The SDK's public surface grows additively; `SessionHandler`/`SessionFactory`
  stay as the low-level extension point; no breaking change. The compatibility
  shim cost is that the SDK carries both surfaces and `Router` must keep
  implementing `SessionHandler`.
- The Rust sample's `Enumerate` response shape is corrected (the typed Router
  returns `EnumerateResponse`), and its `supports_set_pos` advertisement
  becomes false with `SQLSetPos` derived into `unimplemented_functions`
  (correcting a false advertisement; the hello test is updated).
- `ConnectionBackend::connected_count` is required, and
  `EnvironmentBackend::free_env` must be idempotent (called on the request and
  from `close`).
- `Shared<B>` recovers from mutex poisoning and is not re-entrant; the
  application must not clone it outside the Router or hold the lock across
  calls.
- The `Backend` trait's `_with`/`_at` duplicates and `set_cancel` disappear;
  the full request message carries the static-cursor/bookmark fields and the
  `CancelToken` is passed per call.
- The Router's exhaustive match is the drift guard for new proto body
  variants; the generated `Operation` enum remains the authorization
  classification.
- Docs updates and follow-up tasks.

## Alternatives considered

- **Status quo (kitchen-sink `Backend` trait and 34-arm router in each
  sample).** Rejected: it forces every backend to implement or stub the full
  surface and duplicates envelope decisions in three samples.
- **One big `Router` trait with default methods in the SDK.** Rejected: it
  moves the kitchen-sink trait into the SDK and still forces every backend to
  implement or inherit defaults for every operation; capability-split traits
  let a backend implement only what it supports.
- **Enum-based dispatch (`TypedRequest`/`TypedResponse` enums).** Rejected: it
  duplicates the proto `Request.body`/`Response.body` oneofs and adds a second
  type layer to maintain; the proto messages are already typed.
- **Codegen from proto (generate the Router and traits from `driver.proto`).**
  Rejected for now: the generated `Operation` enum already covers the body
  variants, and the capability split is a design choice (which operations
  group into which capability) that codegen would not capture; a future
  codegen could generate the boilerplate from the same proto.
- **Per-operation handler map (`HashMap<Operation, Box<dyn Fn(...)>>`).**
  Rejected: it loses the typed signatures and compile-time exhaustiveness, and
  the capability traits are the typed composition.
- **Moving the router into the SDK without typed traits (the SDK matches on
  `request::Body` and calls a single `Backend` trait).** Rejected: it keeps
  the kitchen-sink trait and does not split capabilities.
- **A separate `Router` trait implemented by the application (the SDK provides
  a blanket `SessionHandler` impl).** Rejected: it is the one-big-trait
  alternative with a different name; the capability-split traits plus the
  SDK-owned `Router` struct give the application only the capability methods.
- **Removing `SessionHandler`/`SessionFactory` in stage 1.** Rejected: it is a
  breaking change and the low-level extension point is still useful; the
  Router implements it.

## Follow-ups

- Implementation task: the capability traits, `Router`, `RouterBuilder`,
  `Capabilities`, `Shared<B>`, `RouterError`, `RouterSessionFactory`, SDK unit
  tests, the Rust sample migration, the `Enumerate` shape fix, the
  `supports_set_pos` correction, and the docs updates.
- C#/Java sample migration (stage 2) or an owner decision to keep them
  sample-local.
- `docs/deferred/open.md`: S5 is ADR-pending until the implementation lands.
- The owner approves this ADR; Status stays `Proposed` until then.
