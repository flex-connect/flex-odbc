# ADR 0023 notes — Typed server SDK router and capability-split backend traits

Companion notes for [ADR 0023](../0023-server-sdk-router.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## 5. Migration path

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
  preserved. Update `docs/developer/sidecar-guide.md` §12 (`:1198-1287`) and
  `docs/developer/grpc-deployment.md` §Server side (`:449-490`).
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
- **Docs updates.** `docs/developer/sidecar-guide.md` §12, `docs/developer/grpc-deployment.md`
  §Server side, and the amended ADR 0015 §6 (ADR 0007 decision 2 is
  unchanged).

## Follow-ups

- Implementation task: the capability traits, `Router`, `RouterBuilder`,
  `Capabilities`, `Shared<B>`, `RouterError`, `RouterSessionFactory`, SDK unit
  tests, the Rust sample migration, the `Enumerate` shape fix, the
  `supports_set_pos` correction, and the docs updates.
- C#/Java sample migration (stage 2) or an owner decision to keep them
  sample-local.
- `docs/tracking/items/`: S5 is ADR-pending until the implementation lands.
- The owner approves this ADR; Status stays `Proposed` until then.
