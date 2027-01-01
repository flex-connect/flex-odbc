# Handle encapsulation (Phase 11, tooling)

Plan task: `11-handle-encapsulation`. Findings: Grok 08 G8-22 (A2) and G8-4
(M4).

This is a **tooling** fixture, not an ODBC function capture. There is no ODBC
reference URL and no Reference digest is needed: this is a behavior-neutral
refactor with no ODBC reference. There is no SQL Server scenario, no
`ScenarioDefinition`, no `REQUIRED_SCENARIOS` change, no baseline JSON, no
`PENDING_REPLAY` work, and no `docs/archive/deferred.md` change. Nothing under
`tools/sqlserver-baseline/`, `test-data/expected/`, or `docs/archive/deferred.md`
changes. The tester changes only this spec and
`test-harness/tests/handle_encapsulation.rs`; the coder implements the newtype
module, the typed ids, the private fields, the intent methods, and the FFI and
perf call-site updates.

## Scope

In scope (behavior-neutral refactor; no wire or ODBC behavior change):

1. **Handle and wire newtypes in one neutral module (G8-22 A2).** Create
   `sdk/src/odbc/handles/ids.rs` defining:
   - `StmtId(NonZeroUsize)`, `DbcId(NonZeroUsize)`, `EnvId(NonZeroUsize)`,
     `DescId(NonZeroUsize)`;
   - `WireConnId(u64)`, `WireStmtId(u64)`;
   - `impl From<StmtId> for WireStmtId`;
   - `DescriptorParent`, an enum with `Statement(StmtId)` and
     `Connection(DbcId)` variants (an implicit descriptor's parent is a
     statement, an explicit one's is a connection).

   Declare `mod ids;` in `sdk/src/odbc/handles/mod.rs` and re-export all seven
   items from `handles`. `ids.rs` is neutral: its non-test code has no `crate::`
   path. Each newtype (and `DescriptorParent`) is defined in exactly one file
   under `sdk/src/`, namely `ids.rs`.

2. **Typed ids replace bare integers (G8-22 A2).** Replace the bare
   `usize`/`u64` ids:
   - `Statement.connection: DbcId`;
   - `Connection.env: EnvId`;
   - `Descriptor.parent: DescriptorParent` (not `usize`);
   - `Descriptor::implicit(kind: DescriptorKind, statement: StmtId)` and
     `Descriptor::explicit(connection: DbcId)`;
   - `AssociatedDescriptor.handle: DescId`;
   - `Connection::connection_id(&self) -> WireConnId` and
     `Connection::set_connection_id(&self, connection_id: WireConnId)`;
   - `sdk/src/odbc/handles/registry.rs` signatures:
     - `alloc_env() -> EnvId`
     - `alloc_dbc(EnvId, WireConnId) -> Option<DbcId>`
     - `alloc_stmt(DbcId) -> Option<StmtId>`
     - `alloc_desc(DbcId) -> Option<DescId>`
     - `get_env(EnvId)`
     - `get_dbc(DbcId)`
     - `get_stmt(StmtId)`
     - `get_desc(DescId)`
     - `get_stmt_and_dbc(StmtId)`
     - `free_statements(DbcId)`
     - `free_descriptors(DbcId)`
   - Replace the `stmt_id as u64` / `statement_id as u64` casts in catalog
     requests in `sdk/src/odbc/ffi/statement.rs` with `WireStmtId` (for example
     `WireStmtId::from(stmt_id)` or `.into()`); the file references
     `WireStmtId`.

3. **Private fields and intent methods (G8-4 M4).** Make the `Statement`,
   `Connection`, and `Environment` fields private (no `pub` fields on those
   three structs, including `pub(crate)`/`pub(super)`/`pub(in ...)`). Add the
   intent methods:
   - `Statement::ensure_no_open_cursor`
   - `Statement::with_cursor`
   - `Connection::is_connected`

   Add the lock-order owners/accessors the FFI and registry need (their names
   are not pinned). Replace the direct `lock(&stmt.result)` /
   `stmt.result.lock()` and `dbc.connected.load` / `.connected.store` /
   `ever_connected` accesses in `sdk/src/odbc/ffi/statement.rs` and
   `tools/perf/src/local.rs` with those methods. No direct `stmt.result` /
   `dbc.connected` / `dbc.ever_connected` field access remains outside
   `sdk/src/odbc/handles/` (including `sdk/src/odbc/connect.rs`,
   `sdk/src/odbc/ffi/{allocation,cancel,connection,env,statement}.rs`,
   `sdk/src/odbc/info.rs`, and `tools/perf/src/local.rs`). Do **not** introduce
   a `StmtState` enum (design debt, G8-7).

Out of scope:

- No logic, behavior, SQLSTATE, wire-protocol, or baseline change. Existing
  unit, ABI, SDK conformance, and golden suites are the behavior oracle.
- No `StmtState` enum (design debt, G8-7).
- No visibility facade (owned by `11-visibility-facade`).
- No new dependencies (the test uses `std` only).
- No change to `scripts/`, `proto/`, `samples/`, `test-data/`,
  `tools/sqlserver-baseline/`, or `docs/archive/deferred.md`.

## Target layout

### 1. `sdk/src/odbc/handles/ids.rs`

- Defines `StmtId`, `DbcId`, `EnvId`, `DescId` as single-field newtypes wrapping
  `NonZeroUsize`.
- Defines `WireConnId` and `WireStmtId` as single-field newtypes wrapping `u64`.
- Implements `From<StmtId> for WireStmtId`.
- Defines `DescriptorParent` with `Statement(StmtId)` and
  `Connection(DbcId)` variants.
- Non-test code has no `crate::` path.
- `sdk/src/odbc/handles/mod.rs` declares `mod ids;` and re-exports `StmtId`,
  `DbcId`, `EnvId`, `DescId`, `WireConnId`, `WireStmtId`, and
  `DescriptorParent` from `ids` (explicit `pub use` or a glob from `ids`).
- Each newtype and `DescriptorParent` is defined in exactly one file under
  `sdk/src/`, and that file is `ids.rs`.

### 2. Typed ids

- `Statement.connection` has type `DbcId`.
- `Connection.env` has type `EnvId`.
- `Descriptor.parent` has type `DescriptorParent` (not `usize`).
- `Descriptor::implicit` takes `(DescriptorKind, StmtId)`.
- `Descriptor::explicit` takes `DbcId`.
- `AssociatedDescriptor.handle` has type `DescId`.
- `Connection::connection_id` returns `WireConnId`;
  `Connection::set_connection_id` takes `WireConnId`.
- `registry.rs` signatures use the typed ids listed in Scope item 2.
- External callers of the typed registry functions (`tools/perf/src/local.rs`,
  `test-harness/tests/sidecar_capabilities.rs`) are updated to the typed ids;
  `to_handle`/`from_handle` remain the opaque-token boundary.
- `sdk/src/odbc/ffi/statement.rs` has no `statement_id as u64` or
  `stmt_id as u64` cast and references `WireStmtId` in non-test code.

Not pinned: `get(id: usize)`, `to_handle(id: usize)`,
`from_handle(handle) -> Option<usize>`, the registry map key, and the
`HandleObject` variants. The coder may keep `usize` internally for the opaque
token map.

### 3. Private fields and intent methods

- `Statement`, `Connection`, and `Environment` struct bodies contain no `pub`
  fields.
- `Statement` defines `ensure_no_open_cursor` and `with_cursor`.
- `Connection` defines `is_connected`.
- `sdk/src/odbc/ffi/statement.rs` has no direct `stmt.result` /
  `statement.result` / `dbc.connected` / `.ever_connected` access and no
  `lock(&stmt.result)` / `stmt.result.lock` / `dbc.connected.load` /
  `.connected.store` access.
- `tools/perf/src/local.rs` has no direct `dbc.connected` /
  `dbc.ever_connected` / `statement.result` / `self.statement.result` access
  (no `.connected.store`, `.ever_connected`, or `.result.lock`).
- No direct `stmt.result` / `dbc.connected` / `dbc.ever_connected` field access
  remains outside `sdk/src/odbc/handles/` in `sdk/src/` or `tools/perf/src/`.
- `StmtState` is absent from `sdk/src/odbc/`.

## Invariants

- Behavior unchanged: no logic, SQLSTATE, wire-protocol, or baseline change.
  The existing unit, ABI, SDK conformance, and golden suites are the behavior
  oracle and must stay green.
- `tools/perf` compiles and its local fixture uses the intent methods;
  `cargo test -p flex-odbc-perf` stays green.
- Newtypes are defined once in `ids.rs`; `ids.rs` is neutral; `handles`
  re-exports all seven items.
- No `pub` fields on `Statement`, `Connection`, or `Environment`; no direct
  handle-field access outside `sdk/src/odbc/handles/`.
- No `StmtState` enum.
- No new dependencies.

## Acceptance

From the repository root in PowerShell 7:

```powershell
cargo fmt --all -- --check
cargo test -q -p flex-odbc-test-harness --test handle_encapsulation -- --test-threads=1
cargo test -q -p flex-odbc --lib -- --test-threads=1
cargo test -q -p flex-odbc-test-harness -- --test-threads=1
cargo build -q -p flex-odbc-test-harness
cargo run -q -p flex-odbc-test-harness -- --library --sidecar "$PWD\target\debug\flex-odbc-mock-sidecar.exe"
cargo build -q -p flex-odbc-perf
cargo test -q -p flex-odbc-perf -- --test-threads=1
.\scripts\gate.ps1
```

All must be green. The unified golden run is the `cargo run` line (the same
command as `CLAUDE.md`). `gate.ps1` skips the perf crate, so the perf build and
test lines are explicit.

## Test contract

`test-harness/tests/handle_encapsulation.rs` is the executable form of this
spec. It is a red structural assertion fixture: it fails on the current tree and
passes once the coder implements the refactor. It adds no dependencies and
reads repository files relative to `CARGO_MANIFEST_DIR`'s parent.

The test normalizes CRLF to LF, strips Rust comments and string literals
(including raw strings) before scanning, and strips `#[cfg(test)]` items for
"non-test code" assertions. It tokenizes cleaned source for path, identifier,
struct-field, enum-variant, and function-signature checks, so formatting and
whitespace do not matter. Re-export assertions accept explicit `pub use` names
or a glob re-export from `ids`.

| Test | Assertion |
| --- | --- |
| `ids_module_defines_handle_and_wire_newtypes` | `sdk/src/odbc/handles/ids.rs` exists and is non-empty; its non-test code has no `crate::` path; it defines `StmtId`, `DbcId`, `EnvId`, `DescId` wrapping `NonZeroUsize`, `WireConnId`/`WireStmtId` wrapping `u64`, `DescriptorParent` with `Statement(StmtId)` and `Connection(DbcId)` variants, and `impl From<StmtId> for WireStmtId`; `handles/mod.rs` declares `mod ids;` and re-exports all seven items from `ids`; each newtype and `DescriptorParent` is defined in exactly one file under `sdk/src/`, namely `ids.rs` |
| `handle_structs_encapsulate_their_fields` | `Statement`, `Connection`, and `Environment` struct bodies contain no `pub` fields; `Statement.connection` is `DbcId`; `Connection.env` is `EnvId`; `Descriptor.parent` is `DescriptorParent` (not `usize`); `Descriptor::implicit` takes `(DescriptorKind, StmtId)`; `Descriptor::explicit` takes `DbcId`; `AssociatedDescriptor.handle` is `DescId`; `Statement` defines `ensure_no_open_cursor` and `with_cursor`; `Connection` defines `is_connected`, `connection_id() -> WireConnId`, and `set_connection_id(WireConnId)`; `StmtState` is absent from `sdk/src/odbc/` |
| `registry_uses_typed_ids` | `registry.rs` signatures: `alloc_env() -> EnvId`; `alloc_dbc(EnvId, WireConnId) -> Option<DbcId>`; `alloc_stmt(DbcId) -> Option<StmtId>`; `alloc_desc(DbcId) -> Option<DescId>`; `get_env(EnvId)`; `get_dbc(DbcId)`; `get_stmt(StmtId)`; `get_desc(DescId)`; `get_stmt_and_dbc(StmtId)`; `free_statements(DbcId)`; `free_descriptors(DbcId)` |
| `ffi_and_perf_use_intent_methods` | `sdk/src/odbc/ffi/statement.rs` has no `statement_id as u64` / `stmt_id as u64` cast, no direct `stmt.result` / `statement.result` / `dbc.connected` / `.ever_connected` access, and references `WireStmtId` in non-test code; `tools/perf/src/local.rs` has no direct `dbc.connected` / `dbc.ever_connected` / `statement.result` / `self.statement.result` access; no direct `stmt.result` / `dbc.connected` / `dbc.ever_connected` field access remains outside `sdk/src/odbc/handles/` in `sdk/src/` or `tools/perf/src/` |

The test does not pin helper/accessor names beyond the three named intent
methods and the typed ids above; the coder may choose accessor names for the
other private fields. It does not pin the registry's internal map key or the
`get`/`to_handle`/`from_handle` signatures.

## Replay plan

- No `ScenarioDefinition`, no `REQUIRED_SCENARIOS` entry, and no
  `PENDING_REPLAY` entry is added or removed: there is no captured ODBC
  behavior in this task.
- Classification: not applicable to tooling. Every test is a host-only tooling
  fixture (`replay: none`, `portability: host`). All run green in their own
  binary after implementation. No SQL Server capture, no baseline JSON, no
  deviation entry in `docs/archive/deferred.md`.
- Behavior regression is frozen by the existing unit, ABI, SDK conformance, and
  golden suites in the acceptance commands, which must stay green.

Per-scenario outcome:

| Scenario | Classification | Fixture commit (red) | After implementation |
| --- | --- | --- | --- |
| `ids_module_defines_handle_and_wire_newtypes` | host-only tooling | red: `ids.rs` is absent, `handles/mod.rs` does not declare or re-export `ids`, and the newtypes are undefined | **green** |
| `handle_structs_encapsulate_their_fields` | host-only tooling | red: `Statement`/`Connection`/`Environment` have `pub` fields, `Statement.connection`/`Connection.env`/`Descriptor.parent`/`AssociatedDescriptor.handle` are `usize`, the intent methods are absent, and `connection_id`/`set_connection_id`/`Descriptor::implicit`/`Descriptor::explicit` use bare integers | **green** |
| `registry_uses_typed_ids` | host-only tooling | red: the registry signatures use `usize`/`u64` | **green** |
| `ffi_and_perf_use_intent_methods` | host-only tooling | red: `ffi/statement.rs` has `statement_id as u64`/`stmt_id as u64` casts and direct `stmt.result`/`dbc.connected` accesses, `tools/perf/src/local.rs` has direct `dbc.connected`/`dbc.ever_connected`/`statement.result` accesses, and other `sdk/src/odbc/` files access `dbc.connected`/`dbc.ever_connected`/`stmt.result` directly | **green** |

## Amendment (ADR 0024, sidecar-client-seam)

ADR 0024 (`docs/adr/0024-sidecar-client-seam.md`) amends the assertions above
and supersedes them where they conflict; the rest of this spec stands. The
executable fixture `test-harness/tests/handle_encapsulation.rs` is updated in
the `sidecar-client-seam` fixture commit:

- `DescriptorParent` becomes a `pub(crate)` enum (not publicly re-exported from
  `handles`) with `Statement(StmtId)` and `Connection(Arc<Connection>)`
  variants; the `Connection(DbcId)` assertion above is superseded.
- `Statement.connection` becomes `Arc<Connection>` (plus its own
  `handle: StmtId`); `Connection.env` becomes `Arc<Environment>` (plus its own
  `handle: DbcId`); the `DbcId`/`EnvId` field assertions above are superseded.
- `Descriptor::explicit` takes `Arc<Connection>`; the `DbcId` assertion above
  is superseded.
- `registry::get_stmt_and_dbc` is removed (the FFI context extractor resolves
  the statement and traverses its explicit parent); the
  `get_stmt_and_dbc(StmtId)` signature assertion above is superseded.
- The public re-export list from `ids` is the six newtypes (`StmtId`, `DbcId`,
  `EnvId`, `DescId`, `WireConnId`, `WireStmtId`); `DescriptorParent` is
  `pub(crate)` and must not be a plain `pub use`.

The newtype shapes, private-field encapsulation, intent methods, typed registry
signatures other than `get_stmt_and_dbc`, and the direct-field-access assertions
above remain unchanged. The new spec
`docs/test-specs/phase-11/sidecar-client-seam.md` covers the seam traits,
explicit parent traversal, `Weak` child maps, the removal guard, and the fake
client/connector.

## Conflicts / pending

- **Combined findings.** The agreed-findings list G8-22 (A2) as
  `11-handle-newtypes` and G8-4 (M4) as `11-handle-encapsulation` (after
  `11-handle-newtypes`). The architect's target combines both into
  `11-handle-encapsulation`; this spec and test cover both.
- **`StmtState` is design debt (G8-7).** It is explicitly out of scope; the
  test asserts its absence from `sdk/src/odbc/`.
- **`Descriptor.parent` is `DescriptorParent`.** The test asserts the enum type
  and rejects `usize`.
- **Registry internals not pinned.** `get(id: usize)`, `to_handle(id: usize)`,
  `from_handle(handle) -> Option<usize>`, the registry map key, and the
  `HandleObject` variants are not pinned; only the listed signatures are.
- **Helper/accessor names not pinned.** Beyond the three named intent methods
  and the typed ids, the coder may choose accessor names for the other private
  fields.
- **Perf crate outside the gate.** `gate.ps1` skips `flex-odbc-perf`; the
  acceptance commands include explicit perf build and test lines.
- No ODBC reference or capture conflict applies; this is a tooling contract.
