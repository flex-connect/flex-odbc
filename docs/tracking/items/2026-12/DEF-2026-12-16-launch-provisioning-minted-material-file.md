---
id: DEF-2026-12-16-launch-provisioning-minted-material-file
kind: def
state: resolved
status_text: resolved (2026-12-16, `7-launch-owned-material`)
title: Launch provisioning minted material files and imported a root
date: 2026-12-16
track: docs
order: 74
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: project-owner direction. The launch registration added by
  `7-launch-mode-guides` (`build-sdk.ps1 -Register -SidecarLaunch`) minted a
  certificate, key, and token under `%LOCALAPPDATA%`, imported the certificate
  into `Cert:\CurrentUser\Root`, and expanded `{cert}`/`{key}`/`{token}` into
  `SidecarLaunchArgs`, so a launched child still depended on
  operator-provisioned files and the system trust store.
- Expected: launch mode owns its authentication material. The host mints a
  random bearer token and an ephemeral self-signed certificate per spawn,
  writes the framed payload to the child's stdin, pins the leaf SPKI, and never
  writes a secret to disk, argv, or the environment (ADR 0021 decision 9,
  ADR 0008 decision 12). Remote endpoints keep TLS and require at least one
  client credential, a certificate pair or a bearer token, instead of mutual
  TLS.
- Resolved: `sdk/src/launcher.rs` mints, frames, and pins;
  `sdk/src/transport.rs` and `sdk/src/ipc/grpc.rs` verify the pin with no store
  fallback; `-Register -SidecarLaunch` writes only the five launch values and
  mints nothing; the operator guides and the Java Power BI demo describe the
  material-free launch path.
