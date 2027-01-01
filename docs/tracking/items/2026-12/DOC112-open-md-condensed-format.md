---
id: DOC112-open-md-condensed-format
kind: grooming
state: wontfix
status_text: resolved (2026-12-30, by design)
title: open.md condensed format omits `- Task:`/`- PR:`
date: 2026-12-27
track: docs
priority: low
effort: S
rationale: rulebook §7.5 prescribes four lines (heading, Function, Needed, Detail), so `scripts/check-backlog.ps1` field checks are vacuous for all 7 open items; the 3 stale warnings come from done-task text matching
evidence: `docs/deferred/open.md:6-39`, `docs/test-specs/phase-11/rulebook-consolidation.md:827-846`, `scripts/check-backlog.ps1:8-24`
action: accept as by-design per rulebook §7.5; revisit if the rulebook restores `- Task:`/`- PR:` fields
source: docs/deferred/backlog-audit.md
updated: 2026-12-30
---

- Evidence: `docs/deferred/open.md:6-39` has only `Function`/`Needed`/`Detail`;
  `docs/test-specs/phase-11/rulebook-consolidation.md:827-846` prescribes
  exactly four lines; `scripts/check-backlog.ps1:8-24` field checks are
  therefore vacuous for all 7 open items, and the 3 stale warnings come from
  done-task text matching instead.
- Smallest action: accept as by-design per rulebook §7.5; revisit if the
  rulebook restores `- Task:`/`- PR:` fields.
- Resolved (2026-12-30, by design): the condensed `docs/deferred/open.md`
  format is intentional. Rulebook §7.5
  (`docs/test-specs/phase-11/rulebook-consolidation.md:827-846`) prescribes
  four lines (heading, Function, Needed, Detail); the durable `- Task:`/`- PR:`
  links live in the canonical item store (`docs/tracking/items/`), not in the
  generated view. `scripts/check-backlog.ps1:8-24` field checks are therefore
  vacuous for open.md by design, and the 3 stale warnings come from done-task
  text matching, not from missing fields. Closed as wontfix; revisit only if
  the rulebook restores `- Task:`/`- PR:` fields to open.md.
