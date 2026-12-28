---
id: DEF-2026-12-17-launch-executable-signature-pin
kind: def
state: resolved
status_text: resolved (2026-12-21, launch-executable-signature-pin)
title: Launch executable signature pin
date: 2026-12-17
track: cross-cutting
order: 65
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: cross-cutting
- Found by: security intake G6-20; task `10-secrets-auth`.
- Observed: the spawn path now checks the launch path's owner and DACL, but it
  does not verify an Authenticode signature or a `SidecarLaunchSha256` value.
- Needed: a separate change adds a signature or hash pin; the per-child SPKI
  pin and token are the current authentication (ADR 0021 §5, decision 9).
- Resolved: task `launch-executable-signature-pin` (PR #854, commit
  `34763fae`): the optional `SidecarLaunchSha256` driver-key value pins the
  launch executable's SHA-256 (64 hexadecimal characters, case-insensitive,
  ASCII-trimmed; absent, empty, or whitespace-only means no pin). A malformed
  value, a mismatch, or an unreadable file is `IM001` before any process is
  created; the check runs at configuration load and again at every spawn. The
  optional pin is the hash pin only (no Authenticode signature check); the
  default with no pin is unchanged. Spec
  `docs/test-specs/phase-7/launch-executable-pin.md`; documented in `BUILD.md`
  and `docs/developer/grpc-deployment.md`.
