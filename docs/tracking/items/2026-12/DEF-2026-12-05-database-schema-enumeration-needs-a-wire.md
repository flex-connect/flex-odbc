---
id: DEF-2026-12-05-database-schema-enumeration-needs-a-wire
kind: def
state: resolved
status_text: resolved (2026-12-15)
title: Database/schema enumeration needs a wire probe
date: 2026-12-05
track: tooling
order: 315
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: architect, while designing the setup dialog
- Observed: the dialog offers a Test button, but listing databases or
  schemas needs a live sidecar query, and the protocol has no probe or
  property-discovery message.
- Expected: enumeration is an optional setup aid; it must not be required to
  render a dialog or connect.
- Resolved: ADR 0019 is accepted (2026-12-15) and the frozen contract in
  `docs/test-specs/phase-6/schema-enumeration.md` is implemented in five
  slices: the proto `supports_enumeration` bits and the mock handler; the host
  service `sdk/src/setup_engine/enumerate.rs`; the dialog seam (#687); the
  provider exchange (#688); and sample adoption with the cross-implementation
  probe (`docs/test-specs/phase-6/schema-enumeration-samples.md`). The
  `.claude/rules/wire-protocol.md` wording is proposed in
  `docs/agent-changes/schema-enumeration-wire-rule.md`.
