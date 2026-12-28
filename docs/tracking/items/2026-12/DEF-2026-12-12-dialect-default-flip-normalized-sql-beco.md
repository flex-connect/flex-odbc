---
id: DEF-2026-12-12-dialect-default-flip-normalized-sql-beco
kind: def
state: resolved
status_text: resolved 2026-12-13
title: Dialect default flip: normalized SQL becomes unconditional
date: 2026-12-12
track: docs
order: 116
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while `0-adr-migration-sections` (ADR 0017 amendment)
- Observed: ADR 0017 §1 made normalization capability-negotiated;
  `HelloResponse.supports_normalized_sql` absent meant raw passthrough, and §7
  kept the raw branch and the capability until the flip.
- Resolved: the owner directed stage 2, and `0-drop-normalized-capability`
  removed the raw branch and the capability, reserved `HelloResponse` field 12,
  and made normalization unconditional (ADR 0017 §7 stage 2, 2026-12-13). No
  request-side `HelloRequest.supports_normalized_sql` mirror was added; the
  response bit alone was sufficient.
