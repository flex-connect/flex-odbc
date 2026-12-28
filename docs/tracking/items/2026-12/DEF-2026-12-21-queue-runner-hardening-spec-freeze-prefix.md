---
id: DEF-2026-12-21-queue-runner-hardening-spec-freeze-prefix
kind: def
state: resolved
status_text: resolved (2026-12-23, queue-runner-hardening-spec-freeze-prefix)
title: `docs/test-specs/phase-11/queue-runner-hardening.md` still describes the doubled `fixture freeze:` prefix
date: 2026-12-21
track: tooling
order: 29
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while `tooling-fix-fixture-revision-trailer-1`.
- Observed: the frozen spec defines `Reason` as the first `check-fixture-freeze.ps1`
  output line (which already starts with `fixture freeze: `) and then says
  `last_error = 'fixture freeze: <Reason>'`, `fixture-freeze-blocked` detail
  `fixture freeze: <Reason>`, and `Message = 'fixture freeze: <Reason>'`, which
  reads as the old doubled prefix. `Test-DeliveryGuard` now emits a single
  `fixture freeze: ` prefix.
- Expected: the spec should define `Reason` as the unprefixed reason or state
  the single-prefix rule so the documented `last_error`, event detail, and
  delivery message match the code.
- Needed: a tester fixture revision to `docs/test-specs/phase-11/queue-runner-hardening.md`;
  this task's scope forbids `docs/test-specs/` changes.
