---
id: DEF-2026-12-08-slice-3-spec-matrix-omits-the-grpc-host
kind: def
state: resolved
status_text: resolved
title: Slice-3 spec matrix omits the gRPC host-only establish-failure branch
date: 2026-12-08
track: docs
order: 197
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-reviewer, while reviewing `7-grpc-only-slice3-fixtures` (Phase 7)
- Observed: `test-harness/tests/transport_failures.rs` branches on
  `!config.uses_pipe()` for the handshake modes. ADR 0008 §5 keeps a host-only
  environment with `08001` stored after a gRPC establish failure, while the pipe
  fails `SQLAllocHandle(ENV)`. The spec's test matrix row `harness_bodies_grpc`
  says "no test file needs a transport branch except the exclusions", which does
  not name this branch; the exclusion table's `transport_failures` row implies
  the split but not the differing assertion.
- Expected: ADR 0008 §5 and the slice-3 spec's "Observable difference, not a
  failure" principle.
- Needed: none. The slice-4 spec's `transport_failures_host_only` row names the
  gRPC branch, and `test-harness/tests/transport_failures.rs` no longer has a
  `uses_pipe` split.
