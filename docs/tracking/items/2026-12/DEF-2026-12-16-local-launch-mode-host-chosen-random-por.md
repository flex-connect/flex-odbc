---
id: DEF-2026-12-16-local-launch-mode-host-chosen-random-por
kind: def
state: resolved
status_text: resolved (2026-12-16, 7-sidecar-launch-random-port)
title: Local launch mode: host-chosen random port
date: 2026-12-16
track: docs
order: 72
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, project-owner direction.
- Observed: launch mode requires a fixed loopback `TransportEndpoint` and
  passes `SidecarLaunchArgs` verbatim, so two host processes that share a
  driver key collide on the bind port and a local deployment must pin a port.
- Expected: ADR 0021 decision 8 — the host chooses a free loopback port,
  substitutes `{port}` in `SidecarLaunchArgs`, dials
  `https://127.0.0.1:<port>`, ignores a configured `TransportEndpoint` in
  launch mode, and retries when another process takes the port.
- Resolved: launch mode reads no endpoint, requires `{port}` in
  `SidecarLaunchArgs`, draws a loopback port per spawn, retries a lost port
  (3 spawn attempts within the deadline), keys the launcher by driver, and
  relaunches on a new port; docs and sample READMEs updated.
