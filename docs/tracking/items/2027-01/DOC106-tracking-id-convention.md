---
id: DOC106-tracking-id-convention
kind: issue
state: resolved
status_text: resolved (2027-01-01, PRs #1225, #1226, #1227)
title: tracking item and audit finding IDs use category codes with a slug
date: 2027-01-01
track: docs
priority: medium
effort: L
rationale: old IDs (D4, G7, F26, DEF-<date>-<slug>) encode the source or process, not the category, and are not readable out of context.
evidence: `docs/tracking/README.md`, `docs/audits/README.md`, `docs/tracking/id-migration-2027-01.md`, `scripts/backfill-tracking-pr-links.ps1`
action: Adopt `<CODE><NNN>-<slug>` with 13 category codes shared by tracking items and audit ledgers; rename existing items and ledger findings in follow-up PRs.
source: operator note (2027-01-01)
updated: 2027-01-01
---

- Function: docs
- Found by: operator, reviewing tracking item IDs
- Observed: tracking item IDs use source/process prefixes (`DEF-<date>-<slug>`,
  `G<n>`, `G<n>-<m>`, `FL<n>`, `DOC-<date>-<slug>`, and short audit prefixes
  `A`, `C`, `CI`, `D`, `DOC`, `DP`, `F`, `M`, `P`, `Q`, `S`, `T`, `V`, `W`)
  that do not say what category
  the item belongs to.
- Expected: every tracking item and audit ledger finding uses
  `<CODE><NNN>-<slug>` (ledger findings `<CODE><NNN>`) with one of 13 category
  codes: `ARC`, `DOC`, `CI`, `CMP`, `CON`, `DP`, `FFI`, `MEM`, `PRF`, `SEC`,
  `TST`, `WIR`, `WFL`. Items are named by content category, not by source or
  process; `kind` keeps provenance.
- Needed: PR 1 documents the convention, commits the old-to-new mapping, and
  fixes `backfill-tracking-pr-links.ps1` switch binding; PR 2 renames the 611
  tracking items and their references and tightens `scripts/tracking/check.ps1`;
  PR 3 renames the audit ledger finding IDs (465, including grooming findings)
  and updates `scripts/audit.ps1`,
  `scripts/check-audit-deliverable.ps1`, and `scripts/gate.ps1`.
- PR: #1225, #1226, #1227
- Resolved (2027-01-01, PRs #1225, #1226, #1227): convention documented in `docs/tracking/README.md` and `docs/audits/README.md`; old-to-new mapping committed in `docs/tracking/id-migration-2027-01.md`; `scripts/backfill-tracking-pr-links.ps1` switch binding fixed and the one-time PR-link backfill applied; 611 tracking items renamed (#1226); 465 audit ledger finding IDs renamed and audit scripts, skills, agents, commands, and CI prefixes updated (#1227).
