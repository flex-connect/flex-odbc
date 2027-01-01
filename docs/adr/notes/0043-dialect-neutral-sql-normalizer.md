# ADR 0043 notes — Dialect-neutral host SQL normalizer

Companion notes for [ADR 0043](../0043-dialect-neutral-sql-normalizer.md). Extracted 2027-01-01.
The ADR is the decision record; this file holds non-decision material only
(implementation status, staged slices, effect lists, follow-ups, migration,
roadmap amendment, tests and documentation).

## Follow-ups

- Implementation lands in the ARC032-tsql-profile-fn-renames task PR.
- The operator applies the `.claude/rules/wire-results.md` and
  `.claude/rules/odbc-execute.md` updates recorded in
  `docs/archive/agent-changes/dialect-neutral-normalizer-wire-rule.md`.
- `docs/audits/architecture/agreed-findings.md` ARC032-tsql-profile-fn-renames status becomes fixed, including
  the MEM005 row; `docs/tracking/items/2026-12/ARC032-tsql-profile-fn-renames.md` is closed and the views are
  regenerated.
- `SQL_ATTR_NOSCAN` suppression of escape unescaping (reference deviation) is
  a follow-up.
- `docs/developer/conformance-matrix.md` `SQLNumParams` and `SQLNativeSql`
  rows are updated.
