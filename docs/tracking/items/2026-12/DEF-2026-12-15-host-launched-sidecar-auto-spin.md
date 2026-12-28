---
id: DEF-2026-12-15-host-launched-sidecar-auto-spin
kind: def
state: resolved
status_text: resolved (2026-12-16, `7-sidecar-launch-idle-stop`)
title: Host-launched sidecar (“auto-spin”)
date: 2026-12-15
track: docs
order: 87
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, project-owner direction.
- Observed: ADR 0007 decision 6 removed the process supervisor and states
  “There is no local-process production mode”; `SidecarCommand`,
  `TransportType`, and `IpcTimeoutMs` are retired and ignored. Every local
  deployment, including the Java Power BI demo, therefore needs an
  operator-started sidecar shell.
- Expected: ADR 0021 defines an opt-in loopback launch mode with
  `SidecarLaunch`, `SidecarLaunchArgs`, `SidecarLaunchTimeoutMs`, and
  `SidecarIdleTimeoutMs`; a shared host-started process with per-environment
  sessions; bounded readiness; a kill-on-close Job Object; an idle stop after
  a grace period with no connected connection (an idle connection holds the
  process); a connected session counting as server activity; and unchanged
  TLS/token authentication. The retired `SidecarCommand` stays retired.
- Needed: none. The server idle policy landed as `7-server-idle-connected-session`
  (#722) and the host launcher as `7-sidecar-launch-idle-stop`, with
  `docs/grpc-deployment.md`, `BUILD.md`, and the sample READMEs updated.
