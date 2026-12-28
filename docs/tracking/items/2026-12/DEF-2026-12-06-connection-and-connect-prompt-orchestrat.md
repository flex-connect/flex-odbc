---
id: DEF-2026-12-06-connection-and-connect-prompt-orchestrat
kind: def
state: resolved
status_text: resolved (2026-12-11, task `7-ffi-orchestration-placement`)
title: Connection and connect-prompt orchestration lives in the thin FFI adapter
date: 2026-12-06
track: cross-cutting
order: 308
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: reviewer, while reviewing `6-setup-prompt-modes`
- Observed: `sdk/src/odbc/ffi/connection.rs` now holds `plan_connect`,
  `run_prompt`, and the phase-3a `connect`, `connect_precheck`, and
  `connect_forwarded` (roughly 250 lines of setup/DSN orchestration), not just
  the C-shaped buffer and handle work that ADR 0003 section 4 assigns to
  `sdk/src/odbc/ffi/`.
- Expected: ADR 0003 section 4 and the `CLAUDE.md` placement rule — behavior
  belongs on the owning object (a `Connection` method or a domain module); the
  FFI entrypoint stays thin.
- Needed: move the connection/connect-prompt behavior onto the connection
  object or a `sdk/src/odbc/` domain module in a focused refactor PR. No
  behavior change. Low; the phase-3a precedent is why this slice extends the
  pattern rather than moving it here.
- Resolved: `7-ffi-orchestration-placement`. The orchestration moved verbatim
  into `sdk/src/odbc/connect.rs` (`ConnectPlan`, `plan_connect`, `run_prompt`,
  `connect`, `connect_precheck`, `connect_forwarded`, and their helpers), and
  sidecar operation-reply mapping moved into `sdk/src/odbc/response.rs` so the
  domain layer does not depend on an `ffi/` module. `ffi/connection.rs` keeps
  the C-ABI entrypoints, handle/argument validation, echo writing, teardown,
  and the setup dialog Test harness. No behavior or wire change; the
  characterization suite in `connection_driver_connect_prompt.rs` and
  `docs/test-specs/phase-7/ffi-orchestration-placement.md` pin it.
