---
id: WIR005-router-unhandled-request-default
kind: issue
state: resolved
status_text: resolved (2026-12-30, task V5, PR #1153)
title: C#/Java `RequestRouter` default returns `08001` + close for unhandled `GetTypeInfo`/`Bulk`
date: 2026-12-27
track: wire
priority: low
effort: M
rationale: C#/Java `RequestRouter` default returns `08001` + close for unhandled `GetTypeInfo`/`Bulk`
evidence: `samples/csharp-sample`, `samples/java-sample`
action: Add explicit `GetTypeInfo`/`Bulk` cases returning `HYC00` (or make the default return `HYC00` for any set body and keep `08001` only for `BodyCase.None`).
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `samples/csharp-sample/src/Controller/RequestRouter.cs:400-405`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/controller/RequestRouter.java:435-441`;
  `crates/flex-odbc-server/src/router.rs:630-633`.
- **Compatibility direction.** Direct-frame/new host → old C#/Java sidecar.
- **Failure mode.** `GetTypeInfo` and `Bulk` have no case in the C#/Java
  routers; the default returns `OperationResponse` `08001` "request had no
  body" with `Close=true`, closing the session. The Rust Router returns `HYC00`
  for an unregistered backend. The samples advertise
  `supports_type_info`/`supports_bulk_operations` false, so the host does not
  send these today; a direct-frame client or a future host that ignores the bit
  gets a session close instead of `HYC00`.
- **Problem.** The default branch conflates "no body" with "unsupported body".
- **Smallest proposed fix.** Add explicit `GetTypeInfo`/`Bulk` cases returning
  `HYC00` (or make the default return `HYC00` for any set body and keep `08001`
  only for `BodyCase.None`).
- **Scope.** One reviewable PR (two samples).
- **Status.** resolved.
- PR: #1153
- Resolved (2026-12-30, task V5): the C# and Java `RequestRouter` now answer
  `GetTypeInfo` and `Bulk` with an `OperationResponse` `success=false`,
  `sql_state="HYC00"`, `Close=false`, matching the Rust router's unsupported
  operation; the default/`BodyCase.None` path still returns `08001` "request
  had no body" with `Close=true`. Parity tests cover both cases in the C# and
  Java sample suites. Marked V5 resolved in `docs/wire/agreed-findings.md`.
