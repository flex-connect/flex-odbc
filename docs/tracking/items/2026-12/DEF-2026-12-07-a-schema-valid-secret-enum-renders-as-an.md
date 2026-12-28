---
id: DEF-2026-12-07-a-schema-valid-secret-enum-renders-as-an
kind: def
state: resolved
status_text: resolved (2026-12-10, task `6-setup-secret-enum`)
title: A schema-valid secret enum renders as an unmasked dropdown
date: 2026-12-07
track: tooling
order: 249
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: coder, while implementing `6-setup-dialog-property-controls`
- Observed: an `enum` property with `"secret": true` is accepted by schema
  validation but maps to the Enum branch of `control_kind`, so it renders as a
  `CBS_DROPDOWNLIST` combo box with its selected value visible.
- Expected: the frozen control-mapping precedence puts the Enum branch ahead of
  `secret`; the value is a choice from a declared closed list, not free text.
- Resolved: schema validation now rejects `secret` on `enum` properties with
  `SchemaError::SecretNotAllowed`, matching the existing Int/Bool precedent; a
  `CBS_DROPDOWNLIST` cannot mask its selection, so a masked closed-list control
  would have to be invented. The `control_kind` precedence is preserved because
  validation prevents the contradictory Enum-plus-secret shape from ever
  reaching it.
