---
id: DEF-2026-12-09-adr-0008-6-abort-grace-backstop-retired
kind: def
state: resolved
status_text: resolved
title: ADR 0008 §6 `ABORT_GRACE` backstop retired
date: 2026-12-09
track: docs
order: 178
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while closing `7-grpc-abort-grace` (Phase 7)
- Observed: the gRPC `SessionAbort::abort` enqueues `IpcError::Aborted` on the
  transport result channel before returning, and the reader loop discards it
  and keeps receiving (`sdk/src/ipc/grpc.rs`, `sdk/src/sidecar.rs`), so the
  blocking `recv` cannot outlive the abort. The five-second grace followed by
  channel teardown had no deterministic trigger and no test in v1.
- Expected: ADR 0008 §6 and ADR 0007 §3 state the sentinel guarantee and no
  watchdog; a future transport that violates the `SessionAbort` contract would
  need its own mechanism.
- Needed: none. `docs/test-specs/phase-7/grpc-abort-grace.md` records the
  decision and the existing tests that pin it.
