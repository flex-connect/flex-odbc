---
id: DEF-2026-12-06-configdsn-add-dialog-reference-says-the
kind: def
state: resolved
status_text: resolved
title: ConfigDSN add dialog: reference says the passed DSN is read-only, ADR 0005 §5 says editable
date: 2026-12-06
track: tooling
order: 279
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-configdsn-dialog`
- Observed: `ConfigDSN` requires `DSN=` in `lpszAttributes` for every request,
  and the phase-2b `DialogModel` makes the Add name field editable per ADR 0005
  §5 ("DSN add | editable, validated"). A dialog or the stub provider can also
  return a different DSN, which the engine uses for Add. The ConfigDSN
  reference's "Adding a Data Source" section says: "If ConfigDSN displays a
  dialog box, it must display any connection information passed to it in
  lpszAttributes. In particular, if a data source name was passed to it,
  ConfigDSN displays that name but does not allow the user to change it."
- Expected: resolve the reference against ADR 0005 §5; no capture exercises it.
- Resolved: `6-setup-configdsn-add-readonly`. ADR 0005 §5 recorded no
  deliberate deviation, so the reference wins: an Add that supplies a DSN shows
  it read-only (the dialog plan's `name_field` is `ReadOnly`), an Add with no
  DSN keeps the editable name so the generic dialog can collect it, and the
  engine pins the final Add name to the supplied DSN so a dialog or provider
  cannot rename it. ADR 0005 §5, the phase-2b spec, and the dialog model are
  changed together.
