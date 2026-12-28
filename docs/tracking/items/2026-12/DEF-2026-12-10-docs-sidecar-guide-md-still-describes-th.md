---
id: DEF-2026-12-10-docs-sidecar-guide-md-still-describes-th
kind: def
state: resolved
status_text: resolved (2026-12-11, document audit D34)
title: `docs/sidecar-guide.md` still describes the removed `-TlsCa` registration
date: 2026-12-10
track: docs
order: 163
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: `task-reviewer`, task `8-auth-docs-reconcile`
- Observed: `docs/sidecar-guide.md` (the registration section, the paragraph
  after the driver-key example) still says the queued `7-grpc-system-trust`
  makes `scripts\build-sdk.ps1 -Register` take the endpoint and credential
  without `-TlsCa`, and that until it lands the script still requires `-TlsCa`
  and the driver still reads `TransportTlsCa`. The script takes
  `-TransportEndpoint` and `-TokenFile` only, and the host ignores the key.
- Expected: the guide states the current registration surface and the system
  trust source, matching `BUILD.md`.
- Needed: update that paragraph in `docs/sidecar-guide.md`, which is outside
  this task's declared `touches`; no code change.
- Resolved (2026-12-11, document audit D34): the paragraph now states that
  `scripts\build-sdk.ps1 -Register` takes the endpoint and credential without
  `-TlsCa`, and that the driver reads no `TransportTlsCa` value.
