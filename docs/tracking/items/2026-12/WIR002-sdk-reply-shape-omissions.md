---
id: WIR002-sdk-reply-shape-omissions
kind: issue
state: resolved
status_text: resolved (2026-12-30, task V2, PR #1123)
title: server SDK reply shape omits `BrowseConnect` (Rust/C#/Java) and `AuthConfig` (C#/Java)
date: 2026-12-27
track: wire
priority: medium
effort: M
rationale: server SDK reply shape omits `BrowseConnect` (Rust/C#/Java) and `AuthConfig` (C#/Java)
evidence: `crates/flex-odbc-server`, `samples/csharp-sample`, `samples/java-sample`
action: Add `ReplyShape::BrowseConnect` and its `BrowseConnectResponse` arm to Rust `service.rs`; add `AuthConfig` and `BrowseConnect` to C#/Java `Shape`, `CancelledResponse`, and `DeniedResponse`.
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `crates/flex-odbc-server/src/service.rs:289-301` (`reply_shape`
  omits `BrowseConnect`); `samples/csharp-sample/src/Server/GrpcService.cs:480-492`
  (`Shape` omits `AuthConfig` and `BrowseConnect`);
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:402-418`
  (same); host `sdk/src/odbc/connect.rs:300-306` (browse unexpected reply →
  HY000) and `:1289-1304` (auth_config handles HY008 Operation, other Operation
  → HY000).
- **Compatibility direction.** Host → server SDK (Rust, C#, Java).
- **Failure mode.** A governed `browse_connect` denial (`42000`), a cancel
  (`HY008`), a busy second data request (`HY010`), or a deadline (`HYT00`)
  returns `OperationResponse` instead of `BrowseConnectResponse`; the host maps
  the unexpected body to `HY000`. For C#/Java, a busy/deadline `auth_config`
  returns `OperationResponse`; the host maps it to `HY000` instead of
  `HY010`/`HYT00`. Rust includes `AuthConfig` in `reply_shape`
  (`service.rs:296`), so only C#/Java have the auth_config gap.
- **Problem.** The reply-shape table used for pre-handler errors is incomplete.
- **Smallest proposed fix.** Add `ReplyShape::BrowseConnect` and its
  `BrowseConnectResponse` arm to Rust `service.rs`; add `AuthConfig` and
  `BrowseConnect` to C#/Java `Shape`, `CancelledResponse`, and `DeniedResponse`.
- **Scope.** One reviewable PR (server SDK + two samples).
- **Status.** resolved.
- PR: #1123
- Resolved (2026-12-30, task V2): Rust `service.rs` adds
  `ReplyShape::BrowseConnect` and its `BrowseConnectResponse` error arm; C# and
  Java `GrpcService` add `AuthConfig` and `BrowseConnect` reply shapes with
  matching failure arms, so governed denials, cancels, busy, and deadline
  errors return the right reply body. Marked V2 resolved in
  `docs/wire/agreed-findings.md`.
