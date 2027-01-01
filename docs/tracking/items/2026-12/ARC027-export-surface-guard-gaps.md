---
id: ARC027-export-surface-guard-gaps
kind: issue
state: resolved
status_text: resolved (2026-12-31, PR #1173)
title: The export-surface guard cannot fail on the "N exported symbols" phrasing and does not scan `.claude/rules/`; counts already drift
date: 2026-12-27
track: architecture
priority: low
effort: M
rationale: The export-surface guard cannot fail on the "N exported symbols" phrasing and does not scan `.claude/rules/`; counts already drift
evidence: `scripts/check-docs-export-surface.ps1`, `docs/developer/conformance-matrix.md`, `.claude/rules/odbc-info.md`, `.claude/rules/odbc-strings-wide.md`
action: extend `$ExportCountPattern` to match `exported symbols` (e.g. `(?:exports|entrypoints|exported\s+symbols)`), add `.claude/rules/` to `$CountFiles`, and correct the stale counts in `conformance-matrix.md:134`, `odbc-info.md:83-84`, and `odbc-strings-wide.md:44`. Add a self-test case using the "N exported symbols" phrasing.
source: docs/architecture/agreed-findings.md
plan: PT-20
updated: 2026-12-31
---

- Evidence:
  - `scripts/check-docs-export-surface.ps1:89`:
    `$ExportCountPattern = '(?i)\b(' + $NumberToken + ')\s+(?:exported\s+)?(?:exports|entrypoints)\b'`.
    It matches "N exports"/"N entrypoints" but not the "N exported symbols"
    phrasing used by the docs, so the export-count check is inert for them.
  - `scripts/check-docs-export-surface.ps1:480-486`: `$CountFiles` lists
    `docs/developer/conformance-matrix.md`, `docs/developer/odbc-support.md`,
    `docs/roadmap.md`, `README.md`, `DEVELOPMENT.md`; it does not include
    `.claude/rules/`.
  - Concrete drift: `docs/developer/conformance-matrix.md:134` says "66
    supported ids, 95 exported symbols, 31 wide"; `docs/developer/odbc-support.md:118`
    says "67 supported ids, 96 exported symbols, 31 wide forms";
    `sdk/abi-tests/exported-symbols.txt` has 96 symbols and 31 wide forms
    (verified by count). `.claude/rules/odbc-info.md:83-84` says "65 supported
    ids (93 exported symbols, 30 of them wide forms)";
    `.claude/rules/odbc-strings-wide.md:44` says "thirty wide entrypoints".
  - The wide-count pattern (`:90`, `:503-507`) does match "31 wide", so the
    wide count is guarded; the export count is not.
- Problem: the guard is the documented surface check for the export list, but
  it cannot catch a wrong "N exported symbols" count, and it never reads the
  normative `.claude/rules/` files. The docs already disagree (95 vs 96) and
  the rules are stale (93/30 vs 96/31). This is the residual of F15's guard
  gap.
- Smallest fix: extend `$ExportCountPattern` to match `exported symbols`
  (e.g. `(?:exports|entrypoints|exported\s+symbols)`), add `.claude/rules/`
  to `$CountFiles`, and correct the stale counts in
  `conformance-matrix.md:134`, `odbc-info.md:83-84`, and
  `odbc-strings-wide.md:44`. Add a self-test case using the "N exported
  symbols" phrasing.
- Scope: one PR in `scripts/check-docs-export-surface.ps1` plus the doc/rule
  count corrections. The `.claude/rules/` edit is interactive-only, as F15
  noted.
- Classification: documented-rule violation (the guard is the documented
  surface check; the rule files are normative).
- Counter-round: accepted (low).
- Status: open (low).
- PR: #1173
- Resolved (2026-12-31, PR #1173): `$ExportCountPattern` matches "N exported symbols"; `$CountFiles` enumerates `.claude/rules/*.md`; counts in `conformance-matrix.md`, `odbc-info.md`, and `odbc-strings-wide.md` are 67 supported ids, 96 exported symbols, 31 wide. Self-tests cover the phrasing and the rules scan path.
