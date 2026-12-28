---
id: DEF-2026-12-18-sidecar-client-seam-adr
kind: def
state: resolved
status_text: resolved (2026-12-22, sidecar-client-seam)
title: Sidecar client seam and explicit handle parents (S6)
date: 2026-12-18
track: cross-cutting
order: 52
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Task: sidecar-client-seam
- Found by: architect, while `11-adr-sidecar-client-seam` (Grok 08 G8-12 / S6; deferred item B6).
- Observed: the ODBC domain depends on the concrete `Sidecar` type and on the
  process-global handle registry: `TransportRuntime::connect`
  (`sdk/src/sidecar.rs:950`) hard-codes `GrpcTransport::connect(plan)` (`:954`),
  `connect_plan` (`sdk/src/odbc/handles/env.rs:732-738`) hard-codes
  `launcher::acquire`/`Sidecar::connect_grpc`, and 175 production registry
  look-ups (19 non-FFI + 156 FFI) resolve parent objects through `REGISTRY`.
  Domain tests therefore need a live gRPC sidecar or `TestServer` plus a
  `GrpcClientPlan`.
- Expected: ADR 0024 (`docs/adr/0024-sidecar-client-seam.md`) decides the
  `SidecarClient`/`SidecarConnector` traits, explicit parent handles
  (`Connection` → `Arc<Environment>`, `Statement` → `Arc<Connection>`, explicit
  `Descriptor` → `Arc<Connection>`), the registry narrowing to the handle table,
  the fake client/connector test seam, and the staged migration after S1/P1/P2.
  The wire protocol and C ABI are unchanged.
- Needed: S6 is ADR-pending: the owner approves ADR 0024, then follow-up
  implementation tasks land stage 1 (seam traits, connector injection, fake
  client tests), stage 2 (explicit parents, registry narrowing, FFI extractor
  integration), and stage 3 (removal of `connect_plan` and domain look-ups).
- Resolved: ADR 0024 is implemented in `sidecar-client-seam`: the `SidecarClient`/
  `SidecarConnector` seam with `GrpcSidecarConnector` and connector injection on
  `Environment`, explicit parent handles (`Connection` → `Arc<Environment>`,
  `Statement` → `Arc<Connection>`, `Descriptor` → `DescriptorParent`), `Weak`
  child maps with parent-token cleanup before the registry drop, the registry
  narrowed to the handle table with FFI extractor resolution and the parent
  removal guard, plus the `#[cfg(test)]` fake client/connector seam.
