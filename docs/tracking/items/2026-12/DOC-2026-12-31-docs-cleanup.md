---
id: DOC-2026-12-31-docs-cleanup
kind: issue
state: resolved
status_text: resolved (2027-01-01, docs cleanup campaign, PR #1221)
title: docs/ cleanup campaign: archive roadmap and deferred, consolidate top-level docs, link Rust to specific ADRs
date: 2026-12-31
track: docs
priority: medium
effort: L
rationale: docs/ still carries roadmap-era and pre-tracking files, duplicate top-level stubs, audit temp snapshots, and stale cross-references that slow navigation and contradict the tracking store.
evidence: `docs/roadmap.md`, `docs/deferred.md`, `docs/architecture/`, `docs/README.md`, `.local/plans/2026-12-31-docs-cleanup-plan.md`
action: Execute the docs cleanup plan step by step as out-of-band PRs: tracking/deferred paths, roadmap archive, architecture/audits, top-level stubs, agent-changes, test-specs, ADR/Rust linkage, and content fixes.
source: operator note (2026-12-31)
updated: 2027-01-01
---

- Function: docs
- Found by: operator, while surveying docs/ for cleanup
- Observed: `docs/roadmap.md` is roadmap-era; `docs/deferred/` and
  `docs/deferred.md` are superseded by `docs/tracking/items/` and
  `docs/tracking/items.csv`; seven top-level `docs/*.md` files are 3-line
  redirect stubs; `docs/architecture/` holds git-ignored audit snapshots; ADRs
  and Rust code reference broad docs instead of specific ADRs.
- Expected: one target layout (`docs/README.md` plus `developer/`, `adr/`,
  `tracking/`, `audits/`, `archive/`), with references pointing at the
  canonical store and specific ADRs.
- Needed: execute the plan in `.local/plans/2026-12-31-docs-cleanup-plan.md`
  one step per PR, with two research agents, one coder, and two reviewers per
  step.
- Progress:
  - Steps 1–5 merged (#1210–#1214).
  - Step 6 (test-specs) skipped (frozen).
  - Step 7a merged (#1215): ADR index, grill-notes move, Rust doc refs.
  - Step 7b-1 merged (#1216): non-decision ADR sections extracted to
    `docs/adr/notes/`.
  - Step 7b-2 merged (#1217): code comments cite specific ADR decisions; docs
    use per-session wording.
  - Step 8 merged (#1218): stale content, counts, and paths fixed in
    current-facing docs.
  - Frozen-path reference fixes (comment and README text only, no baseline
    change, `Fixture-Revision:` trailer): `docs/test-specs/README.md` points
    at ADR 0045 D2, `.claude/skills/odbc-test-author/SKILL.md`, and
    `docs/tracking/items/<YYYY-MM>/<id>.md`;
    `tools/sqlserver-baseline/Scenarios/*.cs` comments cite ADR 0045 D1/D17
    and ADR 0043 decision 1.
  - Left as history: archived docs and ADR/audit `docs/deferred` references;
    tracking item `source:` ledger paths (provenance; not emitted in
    `items.csv`).
- Resolved (2027-01-01): all plan steps merged (#1210–#1220); step 6
  (test-specs) skipped as frozen, with the README and scenario comment
  reference fixes landed in #1220.
- PR: #1221
