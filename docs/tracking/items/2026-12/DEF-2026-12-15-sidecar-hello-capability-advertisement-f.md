---
id: DEF-2026-12-15-sidecar-hello-capability-advertisement-f
kind: def
state: resolved
status_text: resolved (2026-12-23, task hello-capability-advertisement)
title: Sidecar hello capability advertisement for `SQLGetInfo` values
date: 2026-12-15
track: odbc
order: 90
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: SQLGetInfo
- Found by: architect, while `10-sqlgetinfo-driver-overrides`.
- Observed: the per-driver `ODBCINST.INI` `SqlGetInfo.<InfoTypeName>` override
  (BUILD.md "Driver configuration"; `docs/test-specs/phase-4/sql-get-info.md`
  "Per-driver ODBCINST override") corrects a host-owned value without a new
  driver build, but a sidecar cannot advertise a capability value itself.
  flex-powerbi-connector/docs/flex-odbc-required-changes.md section 3 also asks
  for the sidecar hello to carry capability values, behind the per-driver
  override.
- Expected: an additive `HelloRequest`/`HelloResponse` capability
  advertisement (the sidecar reports `SQLGetInfo` values it knows) needs no
  `PROTOCOL_VERSION` bump but needs an ADR and touches `proto/`, the mock, the
  server crate, and every sample. Precedence stays: ODBCINST override > hello
  advertisement > host built-in default > connector-side override.
- Needed: an ADR and a separately queued slice. Not started; this task
  changes no proto, mock, server crate, sample, or `PROTOCOL_VERSION`, and adds
  no half-wired field.
- Proposed: ADR 0028
  (`docs/adr/0028-hello-capability-advertisement.md`, grill notes
  `docs/adr/grill-notes/0028-hello-capability-advertisement-grill-notes.md`) is Proposed
  (2026-12-20; PR #869, commit `c5d73bf4`):
  `HelloRequest.supports_get_info_advertisement = 15`,
  `HelloResponse.supports_get_info_advertisement = 20`, and
  `repeated GetInfoValue get_info_values = 21`; the host sends no new request
  and keeps its built-in defaults when the response bit is absent or false;
  the precedence stays ODBCINST override > hello advertisement > host
  built-in default > connector-side override; no `PROTOCOL_VERSION` bump. No
  proto or host behavior changed yet.
- Needed: the owner approves ADR 0028 (Status to `Accepted`), then the
  follow-up Slice 1 implementation task lands the proto fields, mock fixture
  switches, server crate, samples, exhaustive hello literals, tests, and the
  decision-7 docs.
- Resolved (2026-12-23): ADR 0028 Slice 1 landed as #881 (commit `fdcdf0b2`,
  later widened by ADR 0031 #889): the hello request/response capability
  advertisement (`supports_get_info_advertisement` and the `get_info_values`
  list) is implemented through the proto, server crate, samples, host, and
  tests, keeping the ODBCINST > hello > built-in > connector precedence.
