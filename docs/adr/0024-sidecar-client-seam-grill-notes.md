# ADR 0024 grill notes

Review record, not normative. The durable decisions belong in the ADR.

Date: 2026-12-18. Scope: design only; no implementation was assessed.

## Method

Three independent read-only reviewers, one per lens:

- reference — verified every normative claim against the Microsoft ODBC
  reference pages, the repository rules, and the existing ADRs;
- code-impact — verified every claim about current code (file:line), the
  affected call sites, tests, samples, and wire/proto impact;
- adversarial — attacked the decision itself: alternatives, failure modes,
  migration and rollback, the dual-path and removal criterion, security, cost,
  and what the ADR leaves open.

One counter-round; the architect resolved every challenge. All three lenses
conceded every first-pass challenge in the counter-round; no new challenge was
raised.

## Outcome

24 challenges: 24 resolved, 0 partial, 0 open.

## Challenges

| ID | Lens | Challenge | Resolution | Amendment |
|---|---|---|---|---|
| G1 | reference | The ADR claims "no public Rust API change" and that the rlib is not a published contract, but `flex-odbc` is built as `cdylib` + `rlib` with no `publish = false`, and `pub` items in `pub mod` chains are public Rust API; a `pub(crate)` trait in `pub fn` signatures (`run_handshake`, `install_sidecar`, `sidecar_handle`) is a private-interface leak, and `get_stmt_and_dbc` is removed from the public re-export. | resolved — the ADR states the rlib public Rust surface changes: the traits stay `pub(crate)`; `run_handshake`, `install_sidecar`, `sidecar_handle`, `Connection::env`, `Statement::connection`, `Descriptor::parent`, and `DescriptorParent` are narrowed to `pub(crate)`; `get_stmt_and_dbc` is removed from the public re-export; `Sidecar`'s public methods stay; the C ABI is unchanged; `publish = false` is M3/`11-visibility-facade`, not this ADR. The "no public Rust API change" claim is dropped. | §1 Visibility, Consequences |
| G2 | reference | The `SCRIPTED_*` statics list omits `setup_engine/engine.rs:214` `SCRIPTED_DIALOG`; there are seven, not six. | resolved — added `setup_engine/engine.rs:214` (`SCRIPTED_DIALOG`); seven statics. | Context |
| G3 | reference | `DescriptorParent` accessors are `statement()`/`connection()` (`ids.rs:198,206`), not `statement_token`/`connection_token`; dropping `Copy` requires manual `PartialEq`/`Eq`/`Hash` on the parent token, `parent()` returns by value/clone, and the tests (`descriptor/mod.rs:1595-1596`, `ffi/statement.rs:7795`) must be updated. | resolved — the ADR uses `statement()`/`connection()`, drops `Copy`, defines `PartialEq`/`Eq`/`Hash` on the parent token, returns `parent()` by value/clone, and updates the tests. | §3 |
| G4 | code-impact | Same as G1: the public Rust API claim is wrong and the `pub(crate)` trait in `pub fn` signatures leaks a private interface. | resolved — same as G1. | §1 Visibility, Consequences |
| G5 | code-impact | Same as G3: `DescriptorParent` accessors and derives do not match `ids.rs:188-215` and `descriptor/mod.rs:213-215`. | resolved — same as G3. | §3 |
| G6 | code-impact | Stage 2 test call sites construct `Connection`/`Statement` directly (`descriptor/mod.rs:1592,2533,4366`, `handles/statement.rs:1327,1556-1557`, `handles/connection.rs:355`, `handles/env.rs:847,872`), and `Connection::new` is `pub(super)` (`connection.rs:62`); the ADR does not say how they compile. | resolved — `Connection::new` and `Statement::new` become `pub(crate)` (or `#[cfg(test)]` constructors); the test call sites are listed and updated. | §3 |
| G7 | code-impact | Changing `Environment.connections`/`Connection.statements` to `HashMap<usize, Weak<...>>` breaks `.iter().copied()`/`.drain()` and the public `connections()`/`statements()` accessors (`registry.rs:208,328`, `statement.rs:1248`, `ffi/connection.rs:851`, `ffi/allocation.rs:262`, `env.rs:83`, `connection.rs:123`). | resolved — the accessors change return type and are narrowed to `pub(crate)`; the iterator/drain call sites are listed and updated. | §3 |
| G8 | code-impact | The 153 FFI count omits `handles::get(id)` in `SQLEndTran` (`ffi/connection.rs:793`), `with_diags` (`ffi/diagnostics.rs:408`), and `guard_with_handle` (`ffi/common.rs:52`); the ADR must include them and state how `SQLEndTran`/`with_diags` resolve. | resolved — the count is 156 FFI (connection 17, common 1, diagnostics 1) and 175 total production; `SQLEndTran` (ENV-or-DBC) and `with_diags` (any handle) resolve through the extractor; `guard_with_handle` keeps its boundary look-up. | Context, §3, Consequences |
| G9 | code-impact | The extractor needs a descriptor context (`DescCtx::resolve`) for the descriptor entrypoints (`ffi/statement.rs:7773,8290,8299,8342,8584,8603,8783,8904,8907,8923,8963`), not only `StmtCtx`/`DbcCtx`. | resolved — `DescCtx::resolve` (descriptor plus optional parent statement) is added and the descriptor entrypoints are listed. | §3 |
| G10 | code-impact | `restore_connections` (`env.rs:444`) takes `&Sidecar` and must be in the `&dyn SidecarClient` signature list. | resolved — `restore_connections` is added to the `&dyn SidecarClient` list. | §2 |
| G11 | code-impact | `Environment::with_connector` is unreachable from `alloc_env`/`enumerate_resolved` (`registry.rs:157-159`, `enumerate.rs:97`, `env.rs:59`); the ADR needs an allocation/enumeration entry that accepts the injected connector. | resolved — `alloc_env_with_connector` and a test entry for `enumerate_resolved`/`setup_glue` are added; fake tests use `launch: None` or bypass the launcher. | §2, §4 |
| G12 | code-impact | `Connection` has no `handle` field and `alloc_dbc` uses `register` not `register_with`; the ADR must state `alloc_dbc` switches to `register_with`, `Connection` gains `handle: DbcId`, and `Statement` gains `handle: StmtId`. | resolved — stated in §3. | §3 |
| G13 | code-impact | `SCRIPTED_DIALOG` (`setup_engine/engine.rs:214`) is omitted from the statics list. | resolved — added; seven statics. | Context |
| G14 | code-impact | Stale anchors: `descriptor_handles` is `:634` not `:631`; `Descriptor::implicit`/`explicit` are `:183`/`:196` not `:186`/`:199`; `test_sidecar` is `:1188` not `:1184`. | resolved — corrected. | Context, §4 |
| G15 | adversarial | Same as G1: the public Rust API claim is wrong and the `pub(crate)` trait in `pub fn` signatures leaks a private interface. | resolved — same as G1. | §1 Visibility, Consequences |
| G16 | adversarial | Same as G3: `DescriptorParent` accessors and derives do not match `ids.rs:188-215` and `descriptor/mod.rs:213-215`. | resolved — same as G3. | §3 |
| G17 | adversarial | `Weak::upgrade` races with a concurrent free: `free` holds the `Arc` until `drop(stmt)`/`drop(dbc)` (`registry.rs:267-306`), so an upgrade can succeed after the token is removed. | resolved — `free`/`free_statements`/`free_descriptors` remove the child token from the parent map before dropping the registry entry, and the upgrade is followed by a liveness check (a `freed` flag or registry token check) so a concurrent free is observed as today's `get_*` miss; a test covers the race. | §3, §4 |
| G18 | adversarial | `with_connector` cannot reach enumeration/setup-glue; `establish_sidecar` still calls `DriverConfig::load()`/`grpc_client_plan` and `launcher::establishing`/`register_channel` when `plan.launch.is_some()`; `enumerate.rs:97-98`/`setup_glue.rs:333-334` call `handles::alloc_env()`/`get_env`. | resolved — `establish_with_plan` skips the config load and launcher guard and calls the connector; `alloc_env_with_connector` and a test entry for enumeration/setup-glue are added; fake tests use `launch: None` or a fake connector that ignores the plan; production `establish_sidecar` keeps the config load. | §2, §4 |
| G19 | adversarial | The 19 non-FFI look-ups claim omits helper call sites (`enumerate.rs:200`, `setup_glue.rs:338,345`, `connect.rs:592-606`); `alloc_connect` returns `(DbcId, SQLRETURN)` not `Arc<Connection>`, and `free_test_*` take tokens. | resolved — the helper signatures change: `alloc_env`/`alloc_connect` return the `Arc`/context (or a context struct), `free_test_connection`/`free_test_environment` take resolved objects, and the call sites are listed. | §3 |
| G20 | adversarial | The removal criterion conflicts with `guard_with_handle` (`ffi/common.rs:43-52`), the count table says `ffi/common.rs` 0 (wrong: 1 at `:52`), "one release" is undefined for a single-crate host, and the guard is only a follow-up. | resolved — `guard_with_handle` is in the allowed boundary, the count is corrected (156/175), "one release" is replaced by a named guard (a test or script check added by the implementation task), and the criterion names the allowed sites. | Context, §3, §5, Consequences, Follow-ups |
| G21 | adversarial | Stage sequencing: stage 1 is independent of S1/P1/P2, stage 2 is blocked on P1/P2; the ADR does not name a fallback. | resolved — stage 1 is independent and can land before S1/P1/P2; stage 2 follows P1/P2; if P1/P2 slip, either pull the extractor into stage 2 or keep the dual path with an owner decision. | §5, Follow-ups |
| G22 | adversarial | S7 `test-seams` is for external test crates (`test-harness` uses `test-trust-roots`), where `cfg(test)` is not active; S7's `Seams` value on `Environment` must compose with the connector. | resolved — the fake is `#[cfg(test)]` for the domain tests in `sdk/src`, or `#[cfg(any(test, feature = "test-seams"))]` if an external test crate needs it; the ADR adds no `test-seams` feature (S7 owns it); `Environment` holds both `connector` and (when S7 lands) `Seams`, with a combined constructor. | §4 |
| G23 | adversarial | `GrpcSidecarConnector` duplicates the `plan.launch.is_some()` branch that `launcher::acquire` already handles (`launcher.rs:404-406`). | resolved — `GrpcSidecarConnector` delegates unconditionally to `launcher::acquire(plan)`; the concrete `Sidecar`/`GrpcTransport` stay; the criterion is the hard-coded call site. | §2 |
| G24 | adversarial | The fake description omits `auth_capabilities`/`session_is_dead`; the `#[cfg(test)]` trait method shape differs from the fake's cfg. | resolved — the fake includes `auth_capabilities`/`session_is_dead`; `session_is_dead` is gated consistently (a `#[cfg(test)]` trait method or a test-only extension trait; the fake implements it under the same cfg). | §4 |
