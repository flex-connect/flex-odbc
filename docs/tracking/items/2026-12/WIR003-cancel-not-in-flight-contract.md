---
id: WIR003-cancel-not-in-flight-contract
kind: issue
state: resolved
status_text: resolved (2026-12-29, task V3, PR #1100)
title: cancel for a target not in flight returns `success=false` + SQLSTATE, contradicting ADR 0002
date: 2026-12-27
track: wire
priority: medium
effort: M
rationale: cancel for a target not in flight returns `success=false` + SQLSTATE, contradicting ADR 0002
evidence: `samples/csharp-sample`, `samples/java-sample`, `test-harness/src/bin/mock_sidecar`
action: Return `accepted=true, success=true` with empty `sql_state`/`error_message` when the target is not in flight in C#/Java `Cancel` and the mock's non-matching branches; keep the `HY008`/`HY010` detail only if the ADR is amended.
source: docs/wire/agreed-findings.md
plan: PT-31
updated: 2026-12-31
---

- **Evidence.** `samples/csharp-sample/src/Server/GrpcService.cs:162-182`;
  `samples/java-sample/src/main/java/dev/flexconnect/odbc/server/GrpcService.java:156-173`;
  `test-harness/src/bin/mock_sidecar/mod.rs:6791-6801,6817-6827`;
  `docs/adr/0002-ipc-concurrency-cancellation.md:241-244`; host
  `sdk/src/session.rs:819-835`; `sdk/src/odbc/ffi/cancel.rs:186-236`.
- **Compatibility direction.** Host → C#/Java/mock sidecar.
- **Failure mode.** A cancel that loses the race (target already finished)
  returns `success=false` + `HY008` from C#/Java and `accepted=false,
  success=false` + `HY010` from the mock. The host maps `success=false` to
  `Rejected` → `SQL_ERROR` with the server state (`HY008`/`HY010`), whereas
  ADR 0002 says the server answers `success=true` and no SQLSTATE, and the host
  reports `SQL_SUCCESS`. The Rust service matches the ADR
  (`crates/flex-odbc-server/src/service.rs:229-246`).
- **Problem.** C#/Java/mock cancel replies deviate from ADR 0002 decision 5.
- **Smallest proposed fix.** Return `accepted=true, success=true` with empty
  `sql_state`/`error_message` when the target is not in flight in C#/Java
  `Cancel` and the mock's non-matching branches; keep the `HY008`/`HY010`
  detail only if the ADR is amended.
- **Scope.** One reviewable PR (two samples + mock).
- **Status.** resolved.
- PR: #1100
- Resolved (2026-12-29, task V3): C#/Java `Cancel` and the mock sidecar's
  non-matching cancel branches now return `accepted=true, success=true` with
  empty `sql_state`/`error_message` per ADR 0002 decision 5; the
  unsupported-mode `HYC00` refusal stays. Tests cover a never-seen target, an
  already-finished request, and the `cancel-hang` non-matching branch.
