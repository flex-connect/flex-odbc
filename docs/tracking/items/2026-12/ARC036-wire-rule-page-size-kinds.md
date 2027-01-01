---
id: ARC036-wire-rule-page-size-kinds
kind: grooming
state: resolved
status_text: resolved (2026-12-30, duplicate of F28)
title: the normative wire rule is stale on page size and value kinds
date: 2026-12-27
track: architecture
priority: low
effort: M
rationale: the normative wire rule is stale on page size and value kinds
evidence: Defect: `.claude/rules/wire-protocol.md:87` says `PAGE_SIZE`, 100 rows; code is 500 since #727. `:80-81` lists the `Value` kinds without `date`/`time` (`proto/row.proto:8,9`). `docs/deferred.md:3992` also says "PAGE_SIZE (100)".
action: operator-applied (same constraint as F15); no lane task. The edits are the two lines in the rule and the stale historical sentence in `deferred.md`.
source: docs/architecture/agreed-findings.md
plan: PT-20
updated: 2026-12-30
---

- Defect: `.claude/rules/wire-protocol.md:87` says `PAGE_SIZE`, 100 rows; code
  is 500 since #727. `:80-81` lists the `Value` kinds without `date`/`time`
  (`proto/row.proto:8,9`). `docs/deferred.md:3992` also says "PAGE_SIZE (100)".
- Impact: the path-scoped rule is the normative contract a coder or tester
  follows; F15 already establishes that rule drift is a finding, and a lane
  cannot write `.claude/`.
- Disposition: operator-applied (same constraint as F15); no lane task. The
  edits are the two lines in the rule and the stale historical sentence in
  `deferred.md`.
- Status at 2026-12-26: **still open (low)**. The page-size half is fixed
  (`.claude/rules/wire-protocol.md:110` `PAGE_SIZE` 500); the `Value` kinds
  still omit `date`/`time` (`:100-101` vs `proto/row.proto:31-32`), raised as
  F28.
- Resolved (2026-12-30, duplicate): the page-size half is fixed; the remaining
  `Value`-kinds half is tracked as `F28` (open). No separate work.
