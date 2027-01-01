# ADR 0024 notes — Sidecar client seam and explicit handle parents

Companion notes for [ADR 0024](../0024-sidecar-client-seam.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 5. Dependency on S1/P1/P2 and migration path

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

## Follow-ups

- Implementation tasks: stage 1 (seam traits, connector injection, fake client
  tests; independent of S1/P1/P2), stage 2 (explicit parents, registry
  narrowing, FFI extractor integration; after P1/P2), stage 3 (removal of
  `connect_plan` and domain look-ups).
- A guard (test or script) for the zero-domain-look-up removal criterion.
- Docs updates: module docs in `sdk/src/sidecar.rs` and
  `sdk/src/odbc/handles/`, and the S6 deferred item in `docs/tracking/items/`.
- `docs/tracking/items/`: S6 is ADR-pending until the implementation lands.
- The owner approves this ADR; Status stays `Proposed` until then.
