---
id: DEF-2026-12-07-the-git-ignored-code-map-predates-the-tr
kind: def
state: resolved
status_text: resolved
title: The git-ignored code map predates the transport selector
date: 2026-12-07
track: tooling
order: 254
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `7-transport-config`
- Observed: `docs/architecture/code-map.md` still lists `implementation.cmd`,
  `protocol.type`, and `ipc.mode` as unconditionally required (`:93`), describes
  `alloc_env` as always requiring `ipc.mode=pipe` and parsing/spawning the
  command (`:262`, `:597`), and omits `InvalidTransportType` /
  `InapplicableTransportProperty` (`:101-102`). The file is git-ignored, so the
  refresh cannot be committed with this change.
- Expected: the next architecture-cartographer refresh records `TransportType` (default
  `pipe`), the conditional pipe/grpc values, the grpc host-only `IM001` branch,
  and the two new config error variants. The registry-only change
  (`5-config-registry-only`) also removes the property files and
  `FLEX_ODBC_CONFIG` and adds `FLEX_ODBC_ODBCINST_ROOT`, so the refresh must
  record the registry-only discovery path too.
- Resolved (2026-12-09, task `7-code-map-evaluation`): the refresh postdates
  the slice-4 flip, so it records the gRPC-only transport (no pipe spawn,
  `implementation.cmd`, or `TransportType`) and the registry-only discovery
  path; the pre-flip selector detail is no longer applicable.
- Needed: nothing; the map is regenerated locally under the ignored path.
