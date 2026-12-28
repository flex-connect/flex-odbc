---
id: DEF-2026-12-09-grpc-system-trust-only-follow-ups-for-th
kind: def
state: resolved
status_text: resolved (2026-12-10, tasks `7-grpc-system-trust`, `8-auth-docs-reconcile`)
title: gRPC system trust only; follow-ups for the removed CA key
date: 2026-12-09
track: docs
order: 174
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, task `7-grpc-system-trust-adr`
- Observed: ADR 0008 decisions 1-2 remove `TransportTlsCa` and make the
  Windows system store the only server-trust source; decision 11 settles a
  feature-gated test trust seam. This task updated ADR 0008,
  `docs/grpc-deployment.md`, `BUILD.md`, `docs/sidecar-guide.md`, and this log.
  `DEVELOPMENT.md`, the three sample READMEs, ADR 0007's historical mapping,
  and the phase-5/phase-7 test specs still name the key.
- Expected: `8-auth-docs-reconcile` is the single writer for `DEVELOPMENT.md`
  and the sample READMEs and reconciles them. ADR 0007 remains the historical
  decision record; ADR 0008 supersedes its `TransportTlsCa` row. Historical
  test specs stay as written.
- Needed: the `7-grpc-system-trust` implementation was to remove the key from
  `sdk/src/config.rs` and the PEM-root branch from the transport, move the
  fixture to the test seam, and update `scripts/build-sdk.ps1` and
  `scripts/test-dm.ps1`. The gate builds a feature-enabled test DLL for the
  ABI and `--dll` tiers and asserts the release DLL exports no
  `FlexOdbcTest*` symbol; the release DLL and its ODBC export table stay
  unchanged.
- Resolved (2026-12-10, tasks `7-grpc-system-trust` and
  `8-auth-docs-reconcile`): `7-grpc-system-trust` removed the key and the
  PEM-root branch, moved the fixture to the feature-gated trust seam, and
  updated the scripts, gate, and CI; the release DLL still exports no
  `FlexOdbcTest*` symbol. `8-auth-docs-reconcile` removed the remaining
  `TransportTlsCa` wording from `DEVELOPMENT.md`, the three sample READMEs,
  `BUILD.md`, and ADR 0008's implementation status. ADR 0007 remains the
  historical decision record; historical test specs stay as written.
