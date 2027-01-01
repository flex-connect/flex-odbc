---
id: DEF-2026-12-17-sqlgettypeinfo-is-host-only-a-backend-s
kind: def
state: resolved
status_text: resolved (2026-12-23, task sqlgettypeinfo-backend-catalog)
title: `SQLGetTypeInfo` is host-only; a backend's own types cannot be reported
date: 2026-12-17
track: cross-cutting
order: 59
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: coder, task `10-type-binding-conformance` (F6).
- Observed: `SQLGetTypeInfo`/`SQLGetTypeInfoW` build the host's 18-row ANSI
  table in `sdk/src/odbc/type_info.rs` and send nothing to the sidecar. A
  backend whose SQL types, sizes, prefixes, or searchability differ from the
  host table cannot report them, so an application sees the driver's fallback
  catalog rather than the data source's.
- Needed: an additive type-info request (per-type or all-types, with `max_rows`
  and later pages through `fetch`) plus a capability bit, and an ADR for the
  reply shape. This slice deliberately changes no protocol and adds no request.
- Proposed: ADR 0026 (`docs/adr/0026-type-info-request.md`, grill notes
  `docs/adr/grill-notes/0026-type-info-request-grill-notes.md`) is Proposed (2026-12-20;
  PR #863, commit `3ab6e18b`): an additive capability-gated type-info request
  (`Request.get_type_info = 44`, `HelloRequest.supports_type_info = 13`,
  `HelloResponse.supports_type_info = 18`; the reply reuses
  `OperationResponse` with the first bounded `Page` and later pages through
  `fetch`; absent or false keeps the host-local table with no request; no
  `PROTOCOL_VERSION` bump). No proto or host behavior changed yet.
- Needed: the owner approves ADR 0026 (Status to `Accepted`), then the
  separately queued Slice 1 implementation task lands the wire change, mock,
  server crate, Rust sample, and tests (the C#/Java sample handlers follow as
  `sample-csharp-sqlgettypeinfo` / `sample-java-sqlgettypeinfo`); Slice 2
  (fallback removal) is tracked after every supported sidecar advertises the
  capability.
- Resolved (2026-12-23): ADR 0026 Slice 1 landed as #884 (commit `a890f420`):
  the capability-gated `get_type_info` request (`Request.get_type_info = 44`,
  `HelloRequest.supports_type_info = 13`,
  `HelloResponse.supports_type_info = 18`) is implemented in the proto, server
  crate, samples, host, and baseline; the host-local fallback remains for a
  sidecar without the capability, and Slice 2 fallback removal stays a
  separate later decision.
