---
id: DEF-2026-12-14-adr-0015-7-three-part-names-narrowed-for
kind: def
state: resolved
status_text: resolved (2026-12-14, `java-catalog-identity`)
title: ADR 0015 §7 three-part names narrowed for the Java sample
date: 2026-12-14
track: docs
order: 100
source: docs/deferred/archive/2026-12.md
updated: 2026-12-27
---

- Function: docs
- Found by: architect, while reviewing the `java-catalog-identity` fixture.
- Observed: ADR 0015 §7 says the quoted three-part names
  (`"flex_odbc_test"."dbo"."customers"`) are "Power BI DirectQuery translation
  corpus, mock-only. Java does not claim DirectQuery support." This task makes
  the Java sample report `TABLE_CAT = flex_odbc_test`/`TABLE_SCHEM = dbo` and
  resolve those names on its in-memory H2 database (`IGNORE_CATALOGS=TRUE` on
  the URL), which the Power BI catalog replay now exercises.
- Expected: the task goal (Power BI gap 2 of 3) is authoritative. The Java
  sample still makes no DirectQuery capability claim and no wire, host, or
  proto behavior changes; the ADR is not edited, following the
  `java-h2-arbitrary-sql` precedent (a sample-level narrowing recorded here).
- Needed: none; recorded so ADR 0015 §7's sentence is read as a capability
  scope, not a prohibition on catalog-qualified H2 execution.
- Resolution: implemented in `java-catalog-identity`; the sample sidecar's H2
  database resolves `"flex_odbc_test"."dbo"."customers"`.
