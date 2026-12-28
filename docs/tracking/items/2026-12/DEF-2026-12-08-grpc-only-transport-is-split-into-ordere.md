---
id: DEF-2026-12-08-grpc-only-transport-is-split-into-ordere
kind: def
state: resolved
status_text: resolved
title: gRPC-only transport is split into ordered slices
date: 2026-12-08
track: docs
order: 198
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while queue task `7-grpc-only-transport` (Phase 7)
- Observed: removing the pipe from `sdk/` breaks the harness, ABI tests, mock,
  and samples in the same change; about 1,600 lines of host pipe/config code,
  a 5,900-line pipe mock used by 40 harness fixtures, the ABI export fixture,
  and three sample pipe transports must move together, and the timeout
  refactor reaches every `Environment::request` call site.
- Expected: one green PR per slice, per the task's own instruction.
- Needed: none. The implementation slices landed through the slice-4 pipe flip,
  and slice 5 (this change) completes the current-facing documentation pass.
  `7-sidecar-developer-guide` unblocks after it, and the umbrella task is
  removed when this merges. ADR 0007 decisions 6 and 7 are frozen.
