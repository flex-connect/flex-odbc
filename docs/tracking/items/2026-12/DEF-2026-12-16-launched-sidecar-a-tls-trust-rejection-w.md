---
id: DEF-2026-12-16-launched-sidecar-a-tls-trust-rejection-w
kind: def
state: resolved
status_text: resolved (2026-12-16, `7-launch-mode-guides`)
title: Launched sidecar: a TLS trust rejection waits out a bounded readiness settle
date: 2026-12-16
track: docs
order: 73
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: task-coder, while implementing the ADR 0021 host launcher
  (`7-sidecar-launch-idle-stop`).
- Observed: ADR 0021 decision 4 requires failing a TLS trust rejection
  immediately. Tonic maps a certificate rejection and a connection to a
  listener that has not finished TLS startup to the same `IpcError::Closed`,
  so `sdk/src/launcher.rs` cannot tell them apart. A freshly spawned child
  therefore retries a closed handshake for a bounded 2 s readiness settle
  before failing; an already-running process and an authentication rejection
  still fail immediately.
- Expected: the ADR's "immediately" for a trust rejection.
- Needed: decide whether to keep the bounded settle (current behavior,
  documented in `docs/grpc-deployment.md`) or distinguish the two cases, for
  example by inspecting the handshake error source or probing the TLS
  listener; if kept, the ADR wording should say "after a bounded readiness
  settle".
- Resolution: the bounded settle is kept. `READINESS_SETTLE` in
  `sdk/src/launcher.rs` is 2 s; a failed handshake against an endpoint that
  already accepts is retried only inside that window, then reported as
  `08001`. ADR 0021 decision 3 now describes the failure as happening "inside
  a bounded 2-second readiness settle", and `docs/grpc-deployment.md`
  documents the same behavior.
- Addendum 2026-12-16 (`7-launch-owned-material`): the launch-mode pin verifier
  records a certificate-key mismatch explicitly, so a launched child no longer
  depends on the settle window to tell a trust rejection from a listener that
  has not finished TLS startup. A mismatch is a failed attempt (new port, fresh
  material) and the settle covers only readiness. Operator-started mode is
  unchanged, and there is still no system-store fallback in launch mode.
