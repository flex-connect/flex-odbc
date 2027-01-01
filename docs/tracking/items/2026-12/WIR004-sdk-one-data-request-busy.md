---
id: WIR004-sdk-one-data-request-busy
kind: issue
state: resolved
status_text: resolved (2026-12-29, task V4, PR #1102)
title: C#/Java server SDKs lack the one-data-request busy rule and release the in-flight entry on cancel
date: 2026-12-27
track: wire
priority: medium
effort: M
rationale: C#/Java server SDKs lack the one-data-request busy rule and release the in-flight entry on cancel
evidence: `samples/csharp-sample`, `samples/java-sample`
action: Add a data-slot busy flag in `GrpcSession` (exempt `hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`), return `HY010` on a second data call, and keep the in-flight entry until `RunCall`/`runCall` returns; have `Cancel` trip the token without removing the entry.
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `samples/csharp-sample/src/Server/GrpcSession.cs:152-177`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcSession.java:135-153`;
  `crates/flex-odbc-server/src/session.rs:360-362`;
  `crates/flex-odbc-server/src/service.rs:150-157`;
  `docs/adr/0002-ipc-concurrency-cancellation.md:257-267`.
- **Compatibility direction.** Host/direct-frame → C#/Java sidecar.
- **Failure mode.** C#/Java `BeginCall` only rejects a duplicate request id; a
  second data request blocks on `handlerGate`/`gate` instead of returning
  `HY010`. `Cancel` removes the in-flight entry immediately, so a new data
  request can start while the cancelled handler still runs. ADR 0002 §5
  requires one data operation in flight, `HY010` for a second, and keeping the
  data slot busy until the handler returns.
- **Problem.** The C#/Java server SDKs do not implement the one-data-request
  busy rule or the late-release rule.
- **Smallest proposed fix.** Add a data-slot busy flag in `GrpcSession` (exempt
  `hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`), return
  `HY010` on a second data call, and keep the in-flight entry until
  `RunCall`/`runCall` returns; have `Cancel` trip the token without removing
  the entry.
- **Scope.** One reviewable PR (two samples).
- **Status.** resolved.
- PR: #1102
- Resolved (2026-12-29, task V4): C#/Java `GrpcSession`/`GrpcService` now
  enforce one in-flight data request per session (`HY010` for a second,
  exempting `hello`, `free_stmt`, `disconnect`, `free_connect`, `free_env`),
  keep the in-flight entry and data slot busy until `RunCall`/`runCall`
  returns, and have `Cancel` trip the token without removing the entry.
  Tests cover the second-data-request `HY010`, cancel and dropped-RPC late
  release, exempt admission, and duplicate-id `FailedPrecondition`.
