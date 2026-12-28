---
id: DEF-2026-12-08-configdsn-name-field-rules-beyond-the-ad
kind: def
state: resolved
status_text: resolved
title: ConfigDSN name-field rules beyond the Add-name task
date: 2026-12-08
track: tooling
order: 208
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: tooling
- Found by: reviewer, while reviewing `6-setup-configdsn-add-readonly`
- Observed: (1) Configure keeps the name read-only and ignores a submitted
  name (ADR 0005 §5), while the ConfigDSN reference's "Modifying a Data Source"
  section describes changing the name (remove the old DSN, then add the new
  one). (2) An Add with a non-null `HWND` and a blank-only `DSN=` is normalized
  to "no name" and opens the editable dialog, while the reference says a passed
  DSN must pass `SQLValidDSN` (blank-only is invalid).
- Expected: the ConfigDSN reference.
- Resolved: the dialog sets a DSN's name when the source is created; it does
  not rename an existing source. The ConfigDSN `lpszAttributes` rule displays a
  supplied name without allowing the user to change it, and the "Modifying a
  Data Source" section describes renaming as the caller removing the old DSN
  and adding the new one, not as a dialog edit. Configure therefore keeps the
  name read-only; a caller that wants a rename does remove-then-add. This is
  recorded because the reference describes renaming only in that caller-side
  form. A supplied blank-only `DSN` is invalid (`ODBC_ERROR_INVALID_DSN`), not
  "no name", because a caller that sent `DSN=` meant to name a source. A
  connect prompt displays a supplied name read-only and omits the row when no
  name was supplied; it never edits a name.
- Also resolved in the same change: the setup schema no longer declares a
  `Description` property. The DSN description shown in `[ODBC Data Sources]`
  is registry metadata, and a same-named property persisted a conflicting
  second description under the DSN key.
