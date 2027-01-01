---
id: ARC038-core-flows-abi-grpc-test
kind: grooming
state: resolved
status_text: resolved (2026-12-31; falls out of S1 + S6 + P1 + A5, all merged 2026-12-19..22, plus DP8/DP9)
title: core flows need the ABI plus gRPC to test
date: 2026-12-27
track: architecture
priority: medium
effort: L
rationale: core flows need the ABI plus gRPC to test
evidence: Defect: `sdk/src/lib.rs` says "Unit tests call the exported ABI directly"; catalog, exec, and fetch logic sit inside `unsafe fn` in `ffi/statement.rs` and reach the global `REGISTRY` and a concrete `Sidecar`; `test-harness/Cargo.toml` depends on `flex-odbc` + `flex-odbc-server` + `flex-odbc-rust-sample`.
action: accepted (medium), not standalone; no separate task.
source: docs/architecture/agreed-findings.md
plan: PT-22
updated: 2026-12-31
---

- Defect: `sdk/src/lib.rs` says "Unit tests call the exported ABI directly";
  catalog, exec, and fetch logic sit inside `unsafe fn` in `ffi/statement.rs`
  and reach the global `REGISTRY` and a concrete `Sidecar`;
  `test-harness/Cargo.toml` depends on `flex-odbc` + `flex-odbc-server` +
  `flex-odbc-rust-sample`.
- Correction: not standalone; falls out of S1 + S6 + P1 + A5.
- Disposition: accepted (medium), not standalone; no separate task.
- Status at 2026-12-26: **still open (design debt)**.
  `test-harness/Cargo.toml:27-31` still depends on `flex-odbc`,
  `flex-odbc-rust-sample`, `flex-odbc-server`, and `flex-odbc-test-support`;
  depends on S1. Not refiled.
- Resolution (2026-12-31): resolved by the four dependencies named in the
  correction, all merged before the 2026-12-26 status note: S1 `StmtState`
  (#802/#806, 2026-12-19), S6 sidecar client seam (ADR 0024 #793, #912,
  2026-12-22), P1 catalog template (#796, 2026-12-19), A5 cursor ownership
  (#799, 2026-12-19); DP8 (2026-12-30) moved fetch domain logic to
  `sdk/src/odbc/stmt/fetch.rs` and DP9 (2026-12-30) returned `OdbcError` from
  domain code. `ffi/statement.rs` is split into `ffi/statement/`; production
  code under `ffi/statement/` and `odbc/stmt/` has no `REGISTRY` and no
  concrete `Sidecar`; `odbc::stmt::fetch` tests drive `fetch_rowset` through
  `FakeSidecarClient`/`FakeSidecarConnector` with no gRPC and no exported ABI
  call (`sdk/src/odbc/stmt/fetch.rs:1248-1337`). `test-harness/Cargo.toml:27-31`
  keeps its deps by design: the rust sample is the reference sidecar
  (`grpc_conformance.rs:30`), the server SDK builds the mock sidecar, and
  `flex-odbc` supplies shared types/helpers. Residual: `sdk/src/lib.rs:16`
  comment still holds (many sdk unit tests call exported ABI directly), some
  statement tests still use a live `TestServer` + concrete `Sidecar`
  (`ffi/statement/mod.rs`), and catalog/exec entrypoints remain `unsafe fn`
  for raw pointer reads.
