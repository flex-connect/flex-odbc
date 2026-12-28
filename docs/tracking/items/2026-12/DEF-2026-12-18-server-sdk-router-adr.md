---
id: DEF-2026-12-18-server-sdk-router-adr
kind: def
state: resolved
status_text: resolved (2026-12-22, server-sdk-router)
title: Server SDK typed router and capability-split traits (S5)
date: 2026-12-18
track: cross-cutting
order: 53
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Task: server-sdk-router
- Found by: architect, while `11-adr-server-sdk-router` (Grok 08 G8-11 / S5; deferred item B5).
- Observed: the Rust sample's `Backend` trait (`samples/rust-sample/src/backend/mod.rs:22`)
  has 36 methods (28 required, 8 defaults; only `set_pos` returns `HYC00`) and
  `RequestRouter::route` (`samples/rust-sample/src/controller/mod.rs:37`) has a
  34-arm `request::Body` match; the C# and Java samples mirror both. The server
  SDK (`crates/flex-odbc-server`) is envelope-only and offers only
  `SessionHandler`/`SessionFactory`, so every application writes the full
  dispatch and trait surface.
- Expected: ADR 0023 (`docs/adr/0023-server-sdk-router.md`) decides the typed
  `Router`/`RouterBuilder`/`Capabilities`/`Shared<B>`/`RouterError`/
  `RouterSessionFactory` in `crates/flex-odbc-server`, the capability-split
  traits (`EnvironmentBackend`, `ConnectionBackend`, `StatementBackend`
  required; `CatalogBackend`, `AttributeBackend`, `InfoBackend`,
  `SetPosBackend`, `AuthRefreshBackend`, `EnumerationBackend`,
  `AuthConfigBackend` optional), the public SDK versioning and compatibility
  policy, the envelope-only boundary, and the staged migration path (Rust
  sample stage 1; C#/Java stage 2). The wire protocol is unchanged.
- Needed: S5 is ADR-pending: the owner approves ADR 0023, then a follow-up
  implementation task lands the capability traits, the typed Router, the SDK
  unit tests, the Rust sample migration (including the `Enumerate` shape fix
  and the `supports_set_pos` correction), and the docs updates; the C#/Java
  migration is a stage 2 follow-up.
- Resolved: task `server-sdk-router` (ADR 0023 stage 1) landed the 12
  object-safe capability traits (`EnvironmentBackend`, `ConnectionBackend`,
  `StatementBackend` required; `CatalogBackend`, `AttributeBackend`,
  `InfoBackend`, `SetPosBackend`, `AuthRefreshBackend`,
  `EnumerationBackend`, `AuthConfigBackend`, `TypeInfoBackend`,
  `EndTranBackend` optional), the typed `Router`/`RouterBuilder`/
  `Capabilities`/`Shared<B>`/`RouterError`/`RouterSessionFactory`, the
  exhaustive envelope dispatch and hello derivation, the SDK unit tests, the
  Rust sample migration (9 traits on `CsvBackend`; `supports_set_pos` false
  with derived `SQLSetPos`; `EnumerateResponse` shape), and the docs updates.
  ADR 0023 stays `Proposed`; C#/Java migration is stage 2.
