# Server SDK typed router and capability-split traits (Phase 11, tooling)

Plan task: `server-sdk-router`. Design authority:
`docs/adr/0023-server-sdk-router.md` (S5, G8-11; stage 1).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest: ADR 0023 is a server-SDK refactor with no
wire change and no ODBC behavior change. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` entry, and no `docs/archive/deferred.md` deviation entry. Nothing
under `tools/sqlserver-baseline/` or `test-data/expected/` changes. The tester
changes only this spec and
`crates/flex-odbc-server/tests/server_sdk_router.rs`. The coder implements the
capability traits, the typed router, the SDK unit tests, the Rust sample
migration, the docs updates, and the S5 deferred resolution.

## Scope

In scope (no wire, proto, capability-bit, C ABI, or ODBC behavior change):

1. **Capability traits in `crates/flex-odbc-server`.** Add the 12 object-safe
   capability traits listed in "Capability traits" below (all
   `pub trait X: Send + 'static`), re-exported from `lib.rs`. Every trait method
   takes the typed proto request/response message and returns the typed proto
   response message. The `_with`/`_at` duplicates and `set_cancel` disappear.
   `CancelToken` is passed as `&CancelToken` to the statement, catalog, and
   type-info methods that can scan.
2. **Typed router in `crates/flex-odbc-server`.** Add `Router`,
   `RouterBuilder`, `Capabilities`, `RouterError`, `Shared<B>`, and
   `RouterSessionFactory<F>` (re-exported from `lib.rs`) with the exact shapes
   below. `Router` implements `SessionHandler`; `RouterSessionFactory` implements
   `SessionFactory`. New public items carry doc comments (`#![warn(missing_docs)]`).
3. **Envelope ownership.** The Router owns the envelope decisions in "Router
   envelope contract" (protocol version, missing body, hello derivation,
   `auth_config`, `refresh_auth`, `enumerate`, `free_env` close, direct-call
   `cancel` refusal, attribute-scope validation, absent-capability `HYC00`,
   `unimplemented_functions` derivation) and matches exhaustively on
   `request::Body` with no wildcard. `service.rs` keeps transport checks,
   authorization, hello-once, cancel interception, deadlines, the one-data slot,
   and SDK-generated error replies; it stays authoritative and its behavior is
   unchanged (only `PROTOCOL_VERSION` may move to a shared module or become
   `pub(crate)` so the Router uses the same constant).
4. **SDK unit tests.** Add the named unit tests in "Required new SDK unit
   tests" (module location is the coder's choice; flat tests, `#[test]`).
5. **Rust sample migration.** Remove `trait Backend`, `RequestRouter`, the
   controller handlers, and `CsvSession`'s `SessionHandler` impl; implement the
   capability traits on `CsvBackend` (or separate objects), share it through
   `Shared<CsvBackend>` into `Router`, and wire `grpc.rs` through `Router`
   (`SessionFactory` unchanged). Apply the two intentional behavior changes
   (`supports_set_pos` false + derived `SQLSetPos`; `Enumerate` returns the
   `EnumerateResponse` shape) and migrate the sample tests to the typed requests
   and the named tests in "Rust sample tests".
6. **Docs and deferred resolution.** Update
   `docs/developer/sidecar-guide.md` §12 and
   `docs/developer/grpc-deployment.md` §Server side; resolve
   `DEF-2026-12-18-server-sdk-router-adr` in
   `docs/archive/deferred/archive/2026-12.md`, remove it from `docs/archive/deferred/open.md`,
   and decrement the open count in `docs/archive/deferred.md` from 60 to 59. ADR 0023
   Status stays `Proposed`.

Out of scope:

- No wire-protocol, proto field, capability bit, `HelloResponse` field, or
  `PROTOCOL_VERSION` change; no `Operation` enum change.
- No C# or Java sample change (stage 2); their routers stay as they are.
- No change to the `SessionHandler`/`SessionFactory`/`SessionReply`/
  `CancelToken` public surface (only `CancelToken::cancel` may become
  `pub(crate)` for the SDK token-forwarding test).
- No authorization change; the Router does not authorize and does not call
  `Operation::of`.
- No new dependency; no edit to `samples/` by the tester, `sdk/`, `proto/`,
  `scripts/`, `.claude/`, or `test-data/expected/`.

## Current verified anchors (adaptation to the current tree)

ADR 0023 was written against a 34-variant `Request.body` tree. The current tree
has **36** variants (`get_type_info = 44` from ADR 0026 and `end_tran = 45` from
ADR 0036) and a 24-field `HelloResponse`. The coder implements the ADR
decisions with these recorded adaptations:

| ADR anchor / statement | Current tree |
| --- | --- |
| 34 `Request.body` variants, 23 governed / 11 exempt | 36 variants: 25 governed / 11 exempt (`crates/flex-odbc-proto/build.rs`). The sample's `RequestRouter::route` has 36 arms. |
| 8 optional capability traits (Catalog, Attribute, Info, SetPos, AuthRefresh, Enumeration, AuthConfig) | 10 optional traits: add `TypeInfoBackend` (`get_type_info(&mut self, GetTypeInfoRequest, &CancelToken) -> OperationResponse`) and `EndTranBackend` (`end_tran(&mut self, EndTranRequest) -> OperationResponse`) so every `Request.body` variant maps to a capability. `supports_type_info` is derived from `TypeInfoBackend` registration and `supports_transactions` from `EndTranBackend` registration. Both are capability-bit-gated and add no derived `unimplemented_functions` name (same class as `AuthRefreshBackend`/`EnumerationBackend`/`AuthConfigBackend`). |
| `Capabilities` has 10 fields | Add the current-tree non-derived hello fields: `supports_raw_sql`, `supports_txn_capable`, `supports_get_info_advertisement`, `get_info_values: Vec<GetInfoValue>`, `supports_parameter_arrays`, `supports_user_name`. All 23 non-version `HelloResponse` fields are covered by the mapping in "Hello derivation". |
| Sample `Backend` trait has 36 methods | 37 methods (`get_type_info` added); the trait and all `_with`/`_at`/`set_cancel` methods are removed. |
| Sample hello advertises `supports_set_pos: true` | `CsvBackend` does not implement `SetPosBackend`; the sample registers no `SetPosBackend`, so `supports_set_pos` becomes false and `SQLSetPos` is derived into `unimplemented_functions` (15 entries total). |
| Sample `Enumerate` arm returns `OperationResponse` `HYC00` | No `EnumerationBackend` is registered; the Router answers `EnumerateResponse { supported: false, success: false, sql_state: "", error_message: "", names: [], truncated: false }`. |
| Sample `end_tran` arm returns `OperationResponse` `HYC00` | No `EndTranBackend` is registered; the Router answers `OperationResponse` `HYC00` naming `end_tran`. The sample test still checks `!success` and `HYC00`. |
| `docs/developer/sidecar-guide.md` §12 | Current path `docs/developer/sidecar-guide.md` §12 (`# 12. A tour of the Rust, C#, and Java samples`). |
| `docs/developer/grpc-deployment.md` §Server side | Current path `docs/developer/grpc-deployment.md` §Server side. |

## Capability traits

All traits are `pub`, `Send + 'static`, object-safe (only `&mut self`/`&self`
methods, no generic methods, no `where Self: Sized`, no associated items), and
stored by the Router as `Box<dyn Trait>`. Message types are the
`flex_odbc_proto` root types (the same messages the envelope carries).
"Return" is the exact return type; `free_env` returns `()`.

### Required (the builder requires them)

```rust
pub trait EnvironmentBackend: Send + 'static {
    fn alloc_env(&mut self) -> OperationResponse;
    fn free_env(&mut self);
    fn set_env_attr(&mut self, request: SetEnvAttrRequest) -> OperationResponse;
}

pub trait ConnectionBackend: Send + 'static {
    fn alloc_connect(&mut self) -> OperationResponse;
    fn connect(&mut self, request: ConnectRequest) -> OperationResponse;
    fn disconnect(&mut self, request: DisconnectRequest) -> OperationResponse;
    fn free_connect(&mut self, request: FreeConnectRequest) -> OperationResponse;
    fn connected_count(&self) -> usize;
}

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

### Optional (absent means `HYC00` in the matching response shape and its
capability bit is false)

```rust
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

pub trait AttributeBackend: Send + 'static {
    fn set_statement_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    fn get_statement_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
    fn set_connection_attribute(&mut self, request: SetAttributeRequest) -> AttributeResponse;
    fn get_connection_attribute(&mut self, request: GetAttributeRequest) -> AttributeResponse;
}

pub trait InfoBackend: Send + 'static {
    fn get_info(&mut self, request: GetInfoRequest) -> GetInfoResponse;
}

pub trait SetPosBackend: Send + 'static {
    fn set_pos(&mut self, request: SetPosRequest) -> OperationResponse;
}

pub trait AuthRefreshBackend: Send + 'static {
    fn refresh_auth(&mut self, request: RefreshAuthRequest) -> RefreshAuthResponse;
}

pub trait EnumerationBackend: Send + 'static {
    fn enumerate(&mut self, request: EnumerateRequest) -> EnumerateResponse;
}

pub trait AuthConfigBackend: Send + 'static {
    fn auth_config(&mut self, request: AuthConfigRequest) -> AuthConfigResponse;
}

pub trait TypeInfoBackend: Send + 'static {
    fn get_type_info(&mut self, request: GetTypeInfoRequest, cancel: &CancelToken) -> OperationResponse;
}

pub trait EndTranBackend: Send + 'static {
    fn end_tran(&mut self, request: EndTranRequest) -> OperationResponse;
}
```

`connected_count(&self)` takes `&self`; every other method takes `&mut self`.
No trait method takes `self` by value, has a generic parameter, or is named
`set_cancel`, `*_with`, or `*_at`.

## Router types

```rust
#[derive(Debug, Clone)]
pub struct Capabilities {
    pub implementation: String,
    pub unimplemented_functions: Vec<String>,
    pub supports_cancel: bool,
    pub supports_auth_material: bool,
    pub supports_static_cursor: bool,
    pub supports_bookmarks: bool,
    pub supports_output_parameters: bool,
    pub supports_integrated_auth: bool,
    pub supports_certificate_auth: bool,
    pub supports_wide_decimal: bool,
    pub supports_raw_sql: bool,
    pub supports_txn_capable: bool,
    pub supports_get_info_advertisement: bool,
    pub get_info_values: Vec<GetInfoValue>,
    pub supports_parameter_arrays: bool,
    pub supports_user_name: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RouterError {
    MissingCapability(&'static str),
}
// Display: "missing required capability: {name}"; implements std::error::Error.

pub struct RouterBuilder { /* Capabilities + Option<Box<dyn Trait>> per slot */ }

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
    pub fn type_info(self, backend: impl TypeInfoBackend) -> Self;
    pub fn end_tran(self, backend: impl EndTranBackend) -> Self;
    pub fn build(self) -> Result<Router, RouterError>;
}

pub struct Router { /* required + optional capability trait objects + Capabilities */ }

impl SessionHandler for Router {
    fn call(&mut self, request: Request, token: CancelToken) -> SessionReply;
    fn connected_count(&self) -> usize;
    fn close(&mut self);
}

pub struct Shared<B>(/* Arc<Mutex<B>> */);

impl<B> Shared<B> {
    pub fn new(backend: B) -> Self;
}
impl<B> Clone for Shared<B> { /* Arc::clone; no B: Clone bound */ }
// For each of the 12 capability traits:
// impl<B: Trait> Trait for Shared<B> { /* lock, delegate, recover poisoning */ }

pub struct RouterSessionFactory<F> { /* F */ }

impl<F> RouterSessionFactory<F>
where
    F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static,
{
    pub fn new(factory: F) -> Self;
}

impl<F> SessionFactory for RouterSessionFactory<F>
where
    F: Fn() -> Result<Router, RouterError> + Send + Sync + 'static,
{
    type Session = Router;
    fn create(&self) -> Result<Router, String>; // maps RouterError via to_string()
}
```

- `RouterBuilder::build` checks the required slots in the fixed order
  `environment`, `connection`, `statement` and returns
  `Err(RouterError::MissingCapability("environment"))` (then `"connection"`,
  then `"statement"`) for the first missing one.
- `Shared<B>` locks through a helper that recovers poisoning
  (`lock().unwrap_or_else(|poisoned| poisoned.into_inner())`) and delegates every
  method of every trait `B` implements. `connected_count(&self)` locks for the
  duration of the call. It is not re-entrant (std `Mutex`), and the Router holds
  one `Shared` lock per delegated call, never across calls.
- `Router::connected_count` delegates to the required `ConnectionBackend`
  (`self.connection.connected_count()`); `Router::close` calls
  `EnvironmentBackend::free_env`. `free_env` is called both on the `free_env`
  request and from `close` and must be idempotent.
- For the token-forwarding unit test, `CancelToken` exposes a crate-internal way
  to trip the token (for example `pub(crate) fn cancel(&self)`); this does not
  change its public surface.
- `Router` and the capability traits do not reference `authorization`,
  `governed_operation`, `request_context`, or `Operation::of`; the Router does
  not authorize.

## Router envelope contract

`Router::call` always builds a `Response` with `protocol_version = 1` (the
shared `PROTOCOL_VERSION` constant) and `request_id = request.request_id`, and
returns a `SessionReply { response, close }`.

1. **Protocol version.** If `request.protocol_version != PROTOCOL_VERSION`,
   reply `response::Body::Operation` with `success: false`, `sql_state:
   "08001"`, `error_message: "unsupported protocol version"`, `status:
   OperationStatus::Error as i32`, other fields default, and `close: true`.
   This check precedes the body check.
2. **Missing body.** If `request.body` is `None`, reply the same
   `OperationResponse` shape with `sql_state: "08001"`, `error_message:
   "request had no body"`, and `close: true`.
3. **Hello.** `response::Body::Hello` built from `Capabilities` and the
   registered optional capabilities (mapping below), `close: false`. The
   `HelloRequest` fields are not validated.
4. **Dispatch.** Match `request::Body` exhaustively with **no wildcard arm**;
   each arm calls the matching capability method with the typed request (and
   `&token` for the scanning methods) and wraps the result in the matching
   `Response.body` variant:
   - `Hello` → hello (above); `Cancel` → refusal (below); `Enumerate` → below.
   - `AllocEnv` → `environment.alloc_env()`; `FreeEnv` → below;
     `SetEnvAttr` → `environment.set_env_attr(request)`.
   - `AllocConnect`/`Connect`/`Disconnect`/`FreeConnect` → `connection.*`.
   - `Prepare`/`Execute`/`ExecDirect`/`Fetch`/`FreeStmt`/`FreeCursor`/
     `MoreResults`/`DescribeParam` → `statement.*` (with `&token` where the
     trait signature takes it; `DescribeParam` wraps in
     `response::Body::DescribeParam`).
   - `GetTables`…`GetSpecialColumns` → `catalog.*` (with `&token`), or absent
     `CatalogBackend` → `HYC00` `OperationResponse`.
   - `GetInfo` → `info.get_info(request)` wrapped in
     `response::Body::GetInfo`; absent `InfoBackend` → `HYC00`
     `GetInfoResponse`.
   - `SetAttribute`/`GetAttribute` → attribute-scope rule below.
   - `SetPos` → `set_pos.set_pos(request)` or absent → `HYC00`
     `OperationResponse`.
   - `AuthConfig` → `auth_config.auth_config(request)` wrapped in
     `response::Body::AuthConfig`; absent → `HYC00` `AuthConfigResponse`.
   - `RefreshAuth` → `auth_refresh.refresh_auth(request)` wrapped in
     `response::Body::RefreshAuth`; absent → `HYC00` `RefreshAuthResponse`.
   - `GetTypeInfo` → `type_info.get_type_info(request, &token)` or absent →
     `HYC00` `OperationResponse`.
   - `EndTran` → `end_tran.end_tran(request)` or absent → `HYC00`
     `OperationResponse`.
   - Every reply body except `Hello`, `FreeEnv`, and `Cancel` has `close:
     false`.
5. **Absent optional capability `HYC00`.** The reply uses the operation's
   matching response body shape, `success: false`, `sql_state: "HYC00"`,
   `status: OperationStatus::Error as i32` for `OperationResponse` and
   `AttributeResponse`, and `error_message = "the sidecar does not support
   {operation}"` where `{operation}` is the snake_case envelope name
   (`get_tables`, `get_columns`, `get_primary_keys`, `get_foreign_keys`,
   `get_statistics`, `get_procedures`, `get_procedure_columns`,
   `get_table_privileges`, `get_column_privileges`, `get_special_columns`,
   `set_attribute`, `get_attribute`, `get_info`, `set_pos`, `refresh_auth`,
   `auth_config`, `get_type_info`, `end_tran`). Other fields are default
   (`diagnostics: vec![]`, `methods: vec![]`, `value: None`, etc.).
6. **Absent `EnumerationBackend`.** Reply `response::Body::Enumerate` with
   `EnumerateResponse::default()`: `supported: false`, `success: false`,
   `sql_state: ""`, `error_message: ""`, `names: []`, `truncated: false`.
   No `HYC00`; `close: false`.
7. **Attribute scope.** Before checking whether `AttributeBackend` is
   registered: `AttributeScope::Statement` calls
   `set_statement_attribute`/`get_statement_attribute`;
   `AttributeScope::Connection` calls
   `set_connection_attribute`/`get_connection_attribute`; any other value
   (`Unspecified` or an unknown number) replies `AttributeResponse { success:
   false, sql_state: "HY092", error_message: "unsupported attribute scope",
   status: OperationStatus::Error as i32, value: None, diagnostics: vec![] }`
   wrapped in `response::Body::Attribute`, whether or not `AttributeBackend` is
   registered. A valid scope with no `AttributeBackend` is the `HYC00` rule.
8. **`free_env`.** Call `environment.free_env()`, reply
   `response::Body::Operation` with `success: true`, `status:
   OperationStatus::Success as i32`, other fields default, and `close: true`.
9. **`cancel`.** Always reply `response::Body::Cancel` with `CancelResponse {
   target_request_id: request.target_request_id, accepted: false, success:
   false, sql_state: "HYC00", error_message: "the sidecar does not support
   cancellation", diagnostics: vec![] }`, `close: false`. The Router does not
   check `Capabilities.supports_cancel` and calls no backend. (On the gRPC path
   `service.rs` intercepts cancel first and answers `accepted: true, success:
   true` when supported.)

### Hello derivation

`version = PROTOCOL_VERSION` (1). `implementation =
Capabilities.implementation`. `unimplemented_functions` is the merged list
below. The remaining fields map exactly:

| `HelloResponse` field | Source |
| --- | --- |
| `supports_cancel` | `Capabilities.supports_cancel` (`service.rs` overwrites it from `ServerConfig.advertise_cancel` on gRPC) |
| `supports_auth_material` | `Capabilities.supports_auth_material` |
| `supports_auth_config` | `AuthConfigBackend` registered |
| `supports_static_cursor` | `Capabilities.supports_static_cursor` |
| `supports_auth_refresh` | `AuthRefreshBackend` registered |
| `supports_output_parameters` | `Capabilities.supports_output_parameters` |
| `supports_integrated_auth` | `Capabilities.supports_integrated_auth` |
| `supports_bookmarks` | `Capabilities.supports_bookmarks` |
| `supports_set_pos` | `SetPosBackend` registered |
| `supports_certificate_auth` | `Capabilities.supports_certificate_auth` |
| `supports_enumeration` | `EnumerationBackend` registered |
| `supports_wide_decimal` | `Capabilities.supports_wide_decimal` |
| `supports_raw_sql` | `Capabilities.supports_raw_sql` |
| `supports_type_info` | `TypeInfoBackend` registered |
| `supports_txn_capable` | `Capabilities.supports_txn_capable` |
| `supports_get_info_advertisement` | `Capabilities.supports_get_info_advertisement` |
| `get_info_values` | `Capabilities.get_info_values` (cloned) |
| `supports_parameter_arrays` | `Capabilities.supports_parameter_arrays` |
| `supports_transactions` | `EndTranBackend` registered |
| `supports_user_name` | `Capabilities.supports_user_name` |

### `unimplemented_functions` derivation

Start with `Capabilities.unimplemented_functions` in its declared order, then
append the derived names for absent optional capabilities in this fixed order,
skipping any name already present (exact string match, deduplicated, no
sorting):

1. Absent `CatalogBackend`: `SQLTables`, `SQLColumns`, `SQLPrimaryKeys`,
   `SQLForeignKeys`, `SQLStatistics`, `SQLProcedures`,
   `SQLProcedureColumns`, `SQLTablePrivileges`, `SQLColumnPrivileges`,
   `SQLSpecialColumns`.
2. Absent `AttributeBackend`: `SQLSetStmtAttr`, `SQLGetStmtAttr`,
   `SQLSetConnectAttr`, `SQLGetConnectAttr`.
3. Absent `InfoBackend`: `SQLGetInfo`.
4. Absent `SetPosBackend`: `SQLSetPos`.

`AuthRefreshBackend`, `EnumerationBackend`, `AuthConfigBackend`,
`TypeInfoBackend`, and `EndTranBackend` are capability-bit-gated and derive no
ODBC function name.

### `service.rs` boundary

`service.rs` keeps its protocol-version check (`FailedPrecondition`),
missing-body policy (`InvalidArgument`), hello-once rule, cancel interception
(`accepted: true, success: true` / `HY008`), authorization via
`governed_operation`/`request_context`, deadlines, one-data-request slot, and
the `advertise_cancel` overwrite of `HelloResponse.supports_cancel`. Its
behavior is unchanged; `PROTOCOL_VERSION` stays 1 and is shared with the
Router.

## Rust sample migration

- Remove `samples/rust-sample/src/backend/mod.rs` `trait Backend` (and its
  `Backend` re-export in `lib.rs`), `samples/rust-sample/src/controller/`
  `RequestRouter` and the `EnvironmentHandler`/`ConnectionHandler`/
  `StatementHandler` wrappers, and `CsvSession`'s `SessionHandler` impl in
  `grpc.rs`. The sample non-test code has no `Backend` trait, `RequestRouter`,
  `set_cancel`, `exec_direct_with`, `execute_with`, or `fetch_at`.
- `CsvBackend` implements `EnvironmentBackend`, `ConnectionBackend`,
  `StatementBackend`, `CatalogBackend`, `AttributeBackend`, `InfoBackend`,
  `AuthRefreshBackend`, `AuthConfigBackend`, and `TypeInfoBackend` (on
  `CsvBackend` or a small sample type). `AuthConfigBackend::auth_config`
  returns `ResponseFactory::auth_config()` (anonymous, Basic, integrated,
  certificate). `CsvBackend` does **not** implement `SetPosBackend`,
  `EnumerationBackend`, or `EndTranBackend`.
- Trait methods take the typed proto requests; internal sample helpers may keep
  the filter structs, but the trait methods have no `_with`/`_at` duplicates and
  no `set_cancel`. The sample keeps `CancelFlag`/`CancelCheck` as its internal
  page-provider seam and converts `&CancelToken` with
  `CancelFlag::new(Arc::new(token.clone()))` (or passes a clone into the page
  provider); the old `exec_direct`/`execute`/`fetch` defaults are gone.
- Build one `Shared<CsvBackend>` per session and clone it into the builder
  slots `environment`, `connection`, `statement`, `catalog`, `attributes`,
  `info`, `auth_refresh`, `auth_config`, and `type_info` (not `set_pos`,
  `enumeration`, or `end_tran`), with the sample's `Capabilities`:
  `implementation: "rust-sidecar"`,
  `unimplemented_functions: UNIMPLEMENTED_FUNCTIONS` (the existing 14 names),
  `supports_cancel: true`, `supports_auth_material: true`,
  `supports_static_cursor: true`, `supports_bookmarks: true`,
  `supports_output_parameters: true`, `supports_integrated_auth: true`,
  `supports_certificate_auth: true`, `supports_wide_decimal: true`,
  `supports_raw_sql: false`, `supports_txn_capable: false`,
  `supports_get_info_advertisement: false`, `get_info_values: vec![]`,
  `supports_parameter_arrays: false`, `supports_user_name: false`. Derived:
  `supports_auth_config: true`, `supports_auth_refresh: true`,
  `supports_set_pos: false`, `supports_enumeration: false`,
  `supports_type_info: true`, `supports_transactions: false`.
- The sample hello therefore has 15 `unimplemented_functions`, in order:
  `SQLColumnPrivileges`, `SQLColumns`, `SQLForeignKeys`, `SQLGetConnectAttr`,
  `SQLGetStmtAttr`, `SQLPrimaryKeys`, `SQLProcedureColumns`, `SQLProcedures`,
  `SQLSetConnectAttr`, `SQLSetStmtAttr`, `SQLSpecialColumns`, `SQLStatistics`,
  `SQLTablePrivileges`, `SQLTables`, `SQLSetPos`.
- `grpc.rs` wires the session through `Router` (`SessionFactory` unchanged):
  either `CsvSessionFactory` implements `SessionFactory` with
  `type Session = Router`, loading `CsvBackend` and building the Router (mapping
  `RouterError` with `to_string()`), or it wraps a Router constructor in
  `RouterSessionFactory`. The sample implements no `SessionHandler` of its own.
  The factory still loads the fixture per accepted channel and returns the load
  error as `String`.
- Preserve the direct-call cancel refusal (now the Router's), the `08003`
  connection gate for catalog/attribute/info (the sample implements those
  traits and returns `08003` itself when unconnected), and all other sample
  behavior except the two intentional changes.

## Required new SDK unit tests

Exact `#[test]` function names in `crates/flex-odbc-server/src`:

| Test | Asserts |
| --- | --- |
| `router_dispatches_every_request_body_variant` | One Router with recording backends; every `Request.body` variant reaches its capability method and returns the matching `Response.body` variant. |
| `router_echoes_request_id_and_protocol_version` | `response.request_id == request.request_id` and `response.protocol_version == 1` for hello, operation, error, and cancel replies. |
| `router_passes_typed_request_messages_to_capabilities` | A distinctive field on each typed request (connection id, statement id, query, attribute, etc.) reaches the matching capability method unchanged. |
| `router_rejects_unsupported_protocol_version_with_08001_and_close` | `protocol_version = 2` (including a hello body) → `OperationResponse` `08001` `"unsupported protocol version"`, `close: true`. |
| `router_rejects_missing_body_with_08001_and_close` | `body: None` → `OperationResponse` `08001` `"request had no body"`, `close: true`. |
| `router_hello_maps_capabilities_and_registered_optional_capabilities` | Every `Capabilities` field and every registration-derived bit maps to the matching `HelloResponse` field; `version == 1`. |
| `router_hello_derives_absent_capabilities_and_unimplemented_functions` | Absent optional traits clear their bits and derive the 10 catalog, 4 attribute, `SQLGetInfo`, and `SQLSetPos` names; declared names stay first, derived names append in the fixed order, and duplicates collapse. |
| `router_absent_optional_capability_answers_hyc00_in_matching_shape` | Absent catalog/info/attribute/set_pos/auth_refresh/auth_config/type_info/end_tran each answer `HYC00` with the matching response body shape and `"the sidecar does not support {operation}"`. |
| `router_absent_enumeration_answers_not_supported_without_hyc00` | Absent `EnumerationBackend` → `EnumerateResponse` default shape (`supported: false`, empty state/message/names, `truncated: false`). |
| `router_auth_config_and_refresh_auth_call_registered_backends` | Registered `AuthConfigBackend`/`AuthRefreshBackend` are called with the typed requests and their replies are wrapped in the matching body variants. |
| `router_enumerate_calls_registered_backend` | Registered `EnumerationBackend` is called and its `EnumerateResponse` is returned unchanged. |
| `router_free_env_replies_success_with_close_and_calls_free_env` | `FreeEnv` calls `free_env` once, replies success `OperationResponse` with `close: true`. |
| `router_close_and_free_env_are_idempotent` | Repeated `FreeEnv` and `SessionHandler::close` calls call `free_env` each time and leave the backend state released without error. |
| `router_direct_call_cancel_refusal_ignores_supports_cancel` | Direct `Router::call(Cancel)` returns `accepted: false`, `success: false`, `HYC00`, the refusal message, `target_request_id`, and does not call a backend, for both `supports_cancel` true and false. |
| `router_attribute_scope_is_validated_before_absent_attribute_backend` | `SetAttribute`/`GetAttribute` with `Unspecified` or an unknown scope → `AttributeResponse` `HY092` `"unsupported attribute scope"` even with no `AttributeBackend`; valid scopes with no backend → `HYC00`. |
| `router_passes_cancel_token_to_scanning_methods` | A tripped token passed to `Router::call` is observed as cancelled by every statement, catalog, and type-info scanning method. |
| `router_connected_count_delegates_to_connection_backend` | `Router::connected_count` returns the connection backend's count. |
| `router_connected_count_keeps_connected_idle_watcher_alive` | With `connected_count() == 1`, `SessionSlot::begin_idle_close(idle = 1ms, connected = 1h)` is false after a 10ms wait; with `0` it is true. |
| `router_missing_required_capability_names_the_slot` | `build()` returns `MissingCapability("environment")`, then `"connection"`, then `"statement"` in that order; `Display` is `missing required capability: <slot>`. |
| `capability_traits_are_object_safe` | Compile-time `Box<dyn Trait>` coercions for all 12 traits. |
| `shared_backend_shares_state_across_clones` | A `Shared<B>` clone sees state mutated through another clone. |
| `shared_backend_delegates_every_capability_trait` | A backend implementing all 12 traits delegates every method through `Shared<B>`. |
| `shared_backend_recovers_from_poisoning` | A panic inside one delegated call poisons the mutex; the next call through `Shared<B>` succeeds and sees the state. |
| `shared_backend_is_not_reentrant` | Inside a delegated call a probe holding a clone of its own `Shared` observes `try_lock` fails (the lock is held); after the call returns it succeeds. |
| `router_session_factory_wraps_router_constructor` | `RouterSessionFactory::new` creates a `Router`; a constructor error maps to `to_string()`; `type Session = Router`. |
| `router_implements_session_handler_compatibility_adapter` | A `Router` is usable as `Box<dyn SessionHandler>` and through `bind`/`SessionFactory`. |
| `router_dispatch_match_is_exhaustive_without_wildcard` | The Router's `request::Body` match has one arm per proto variant (36) and no wildcard arm. |
| `router_dispatches_type_info_set_pos_and_end_tran_capabilities` | `TypeInfoBackend`, `SetPosBackend`, and `EndTranBackend` dispatch, hello bits (`supports_type_info`, `supports_set_pos`, `supports_transactions`), and absent `HYC00` shapes. |

## Rust sample tests

Existing sample tests migrate to the Router and typed requests (with
`&CancelToken::default()` for scanning methods; cancellation tests may use the
internal `CancelFlag` helper). Required `#[test]` names in
`samples/rust-sample/src`:

| Test | Change / assertion |
| --- | --- |
| `hello_advertises_auth_refresh` | Kept; hello still advertises `supports_auth_refresh`. |
| `hello_declares_the_starter_gaps` | Updated: `supports_set_pos` is false; `unimplemented_functions` has the 15 names above (declared 14 + `SQLSetPos`). |
| `hello_advertises_supports_integrated_auth` | Kept. |
| `hello_advertises_supports_certificate_auth` | Kept. |
| `hello_omits_the_enumeration_capability` | Kept. |
| `enumerate_request_answers_the_enumerate_not_supported_shape` | Replaces `enumerate_request_is_refused_as_unsupported`; asserts `response::Body::Enumerate` with `supported: false`, `success: false`, `sql_state: ""`, `error_message: ""`, empty `names`, `truncated: false`. |
| `end_tran_request_is_refused_as_unsupported` | Kept; `OperationResponse` `HYC00` from the absent `EndTranBackend`. |
| `auth_config_lists_certificate` | Kept. |
| `accepts_the_certificate_marker` | Kept. |
| `auth_config_lists_integrated` | Kept. |
| `accepts_the_integrated_marker` | Kept. |
| `rejects_an_unknown_auth_family` | Kept. |
| `refresh_auth_replies_with_its_own_body` | Kept. |
| `grpc_session_routes_hello_alloc_env_and_free_env` | Kept; session is `Router`. |
| `grpc_flag_parsing_requires_tls_and_a_credential` | Kept. |
| `grpc_end_to_end_serves_the_sample_over_tls` | Kept. |
| `router_keeps_the_08003_gate_for_catalog_attributes_and_info` | New: unconnected catalog, attribute, and info calls through the sample Router return `08003`. |
| `router_refuses_a_direct_cancel_call` | New: direct `Router::call(Cancel)` returns the refusal shape. |
| `router_advertises_type_info_and_dispatches_it` | New: hello advertises `supports_type_info` and a type-info request reaches `CsvBackend`. |

The old test name `enumerate_request_is_refused_as_unsupported` is removed.

## Docs and deferred resolution

- `docs/developer/sidecar-guide.md` §12: describe the capability-split traits
  and the typed `Router`/`RouterBuilder`/`Capabilities`/`Shared<B>`/
  `RouterError`/`RouterSessionFactory`; update the Rust sample tour
  (`CsvBackend` implements the traits, `Shared<CsvBackend>` fills the builder
  slots, `grpc.rs` returns `Router`, `RequestRouter`/`Backend` are gone); update
  the `flex-odbc-server` surface list, the capability/method list, and the
  add-a-backend steps. Keep the C#/Java section noting stage 2 is unchanged.
- `docs/developer/grpc-deployment.md` §Server side: state that the Rust server
  SDK provides the capability traits and the typed Router
  (`RouterBuilder`/`Capabilities`/`Shared`/`RouterSessionFactory`) on top of
  `SessionHandler`/`SessionFactory`, and that the idle policy still uses
  `ConnectionBackend::connected_count` through the Router.
- `docs/archive/deferred/archive/2026-12.md`: change the
  `DEF-2026-12-18-server-sdk-router-adr` heading to `resolved (2026-12-22,
  server-sdk-router)` and add a `- Resolved:` bullet describing the landed
  capability traits, typed Router, sample migration, and docs updates.
- `docs/archive/deferred/open.md`: remove the `DEF-2026-12-18-server-sdk-router-adr`
  entry.
- `docs/archive/deferred.md`: `Open items: 59 in docs/archive/deferred/open.md.` (from 60); the
  archive index row for 2026-12 stays 381.
- `docs/adr/0023-server-sdk-router.md`: Status stays `Proposed`.

## Structural contract test

`crates/flex-odbc-server/tests/server_sdk_router.rs` is a std-only, tree-reading
integration test (no dependency on the new API, so it compiles on the
pre-refactor tree and fails there). It asserts:

- `capability_traits_are_defined_object_safe_and_complete`: all 12 traits are
  public, `Send + 'static`, object-safe, with the exact method names, receivers,
  parameter types, and return types above, and none of the removed names.
- `router_types_builder_shared_and_factory_are_complete`: `Router`,
  `RouterBuilder` (all 14 methods), `Capabilities` (16 public fields),
  `RouterError` (variant, derives, Display/Error, message), `Shared<B>`
  (`new`, `Clone` without `B: Clone`, 12 blanket impls, poisoning recovery),
  `RouterSessionFactory` (`new`, `SessionFactory`, `type Session = Router`),
  `Router`'s `SessionHandler` impl, and the `lib.rs` re-exports.
- `router_owns_envelope_decisions_and_exhaustive_dispatch`: the Router's
  `SessionHandler::call` body matches all 36 `request::Body` Rust variants
  (PascalCase) with no top-level wildcard, calls every capability method, produces all 9 response
  body variants, contains the `08001`/`HYC00`/`HY092`/cancel refusal strings,
  and does not reference authorization; `close` calls `free_env`;
  `connected_count` delegates; `service.rs` still owns the transport checks.
- `rust_sample_migrates_to_capability_traits_and_router`: no `trait Backend`,
  `RequestRouter`, `set_cancel`, `_with`/`_at` duplicates, or sample
  `SessionHandler` impl; required capability traits implemented and
  `SetPosBackend`/`EnumerationBackend`/`EndTranBackend` not implemented;
  `Shared`, `RouterBuilder`, `Capabilities`, and `Router` wiring in `grpc.rs`;
  `CancelFlag::new` token conversion; the required sample test names.
- `sdk_required_unit_tests_exist`: all 28 SDK unit test names exist with
  `#[test]`.
- `rust_sample_required_tests_exist`: all 19 sample test names exist with
  `#[test]`; the renamed enumerate test is present and the old name is gone;
  the sample test source references `SQLSetPos` and `EnumerateResponse`.
- `docs_describe_the_router_and_capability_traits`: the two doc sections contain
  the Router and trait names; ADR 0023 Status stays Proposed.
- `deferred_server_sdk_router_adr_is_resolved`: the archive heading is
  `resolved (...)`, the entry has a `Resolved:` bullet, `open.md` no longer
  lists it, and `docs/archive/deferred.md` says 59.
- `wire_protocol_and_stage_two_samples_are_unchanged`: `proto/driver.proto`
  still has 36 `Request.body` variants and 9 `Response.body` variants; the
  server's `PROTOCOL_VERSION` is 1 and the Router uses it; the sample's
  `PROTOCOL_VERSION` is 1; `session.rs` still defines the unchanged
  `SessionHandler`/`SessionFactory`/`SessionReply`/`CancelToken` surface; the
  C# and Java `RequestRouter` files are still present.

## Acceptance

Run from the repository root in PowerShell 7:

```powershell
cargo test -q -p flex-odbc-server --test server_sdk_router -- --test-threads=1
cargo test -q -p flex-odbc-server -- --test-threads=1
cargo test -q -p flex-odbc-rust-sample -- --test-threads=1
.\scripts\gate.ps1
```

The structural test is red on the pre-refactor tree for the missing traits,
Router, sample migration, docs, and deferred resolution; it passes after the
implementation. The existing SDK tests and sample tests stay green, with the
two intentional sample behavior changes in the updated assertions.

## Replay plan

Tooling fixture: no SQL Server scenario, no baseline JSON, no `REQUIRED_SCENARIOS`
entry, and no `PENDING_REPLAY` work. Every structural assertion above is replayed
by `cargo test -p flex-odbc-server --test server_sdk_router`; the behavioral
assertions are replayed by the SDK and sample test suites and the gate. No
captured SQL is added or changed.

## Conflicts and pending items

- ADR 0023's 34-variant and 8-optional-trait counts predate ADR 0026 and ADR
  0036. The adaptation adds `TypeInfoBackend`/`EndTranBackend` and the six
  current-tree `Capabilities` fields; no wire or capability-bit change.
- `Capabilities` has no `supports_type_info`/`supports_transactions` fields:
  both bits derive from registration, matching the ADR rule that an application
  cannot advertise an operation-backed capability it did not register.
- `CancelToken::cancel` is made `pub(crate)` (or an equivalent crate-internal
  test helper is added) only so the token-forwarding unit test can trip the
  token; the public surface is unchanged.
- No ODBC reference or capture applies; no `docs/archive/deferred.md` deviation entry.
