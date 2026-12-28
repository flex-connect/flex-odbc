---
id: DEF-2026-12-08-grpc-cancel-hang-cannot-produce-the-canc
kind: def
state: resolved
status_text: resolved
title: gRPC `cancel-hang` cannot produce the cancel report line
date: 2026-12-08
track: docs
order: 196
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-coder, while implementing `7-grpc-only-slice3-fixtures` (Phase 7)
- Observed: with `MOCK_SIDECAR_MODE=cancel-hang`, the gRPC server SDK intercepts
  `CancelRequest` before the mock handler, so the mock never appends the
  `request cancel` report line the pipe writes.
- Expected: ADR 0007 capability-negotiated cancel; the host behavior is covered
  by
  `grpc_conformance::connection_cancel_reports_hy008_and_the_session_survives`
  and the `sdk/src/odbc/ffi/cancel.rs` unit tests.
- Needed: none. Slice 4 retires the pipe mock and deletes the ABI report-line
  test `cancel_handle_interrupts_a_hung_connect_through_the_dll`; no
  `flex-odbc-server` cancel observer is added.
