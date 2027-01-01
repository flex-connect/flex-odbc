# Tracking

One canonical item store, a generated view, and transient inlets.

## Model

- **Inlets** are transient sources that propose candidates: the audit ledgers
  (`docs/audits/*/agreed-findings.md`), GitHub issues, the deterministic backlog scan
  (`tools/backlog-dashboard/backlog_scan.py`), ADR grill open questions, and
  operator notes. An inlet never owns an item's state. When an inlet finding is
  accepted, record it as an item and link the inlet in `source`.
- **Items** are the canonical store: one file per item under
  `docs/tracking/items/<YYYY-MM>/<id>.md`, bucketed by the item's `date` month.
  The item carries its state, verdict, and links. Git is the store; no external
  service is required to read or edit it.
- **Views** are generated from the items and never edited by hand:
  `docs/tracking/items.csv` (one line per item). The old deferred views
  (`docs/deferred/open.md` and `docs/deferred/archive/YYYY-MM.md`) are
  archived under `docs/archive/deferred/` and no longer generated.
- **Sprint views** are transient: a dated plan under `.local/plans/` (for
  example the PT table) selects items for a wave. It is not tracked and never
  owns state.
- **GitHub issues** are an optional inlet and outlet mirror. They are never the
  store: a local agent must be able to read and update tracking offline. The
  architect is the only role that files GitHub issues, in a batch the user
  approves.
- **SQLite** (`.local/queue/backlog.sqlite`) is an optional local cache only;
  it is never authoritative.

## Item file

`docs/tracking/items/<YYYY-MM>/<id>.md` is frontmatter between `---` lines,
then the item body as markdown bullets. The bucket directory is the `date`
month; the checker fails when they disagree.

```markdown
---
id: WFL101-token-opt-compaction-window
kind: def
state: deferred
status_text: open
title: compaction window 256000 -> 192000/160000 decision waits for a week of per-model usage data
date: 2026-12-26
track: workflow
order: 1
priority: low
effort: S
rationale: one line
evidence: `path:line`, ...
action: what to do, or the trigger that reopens the decision
summary: one-line condensed Needed for the item
source: operator note
updated: 2026-12-27
---

- Function: tooling
- Found by: ...
- Observed: ...
- Expected: ...
- Needed: ...
```

Fields:

- `id` (required): stable, never reused. Format `<CODE><NNN>-<slug>`: a
  category code, a three-digit zero-padded number, and a lowercase kebab-case
  slug. `DP` and `CI` are two-letter codes; the rest are three letters. The
  file name is `<id>.md`.

  | Category (`track`) | Code | Example |
  |---|---|---|
  | architecture | `ARC` | `ARC026-ansi-truncation-reencode` |
  | docs | `DOC` | `DOC103-repository-folder-layout` |
  | ci | `CI` | `CI001-ci-docs-only-rust-read` |
  | compliance | `CMP` | `CMP015-ansi-column-dbcs-split` |
  | concurrency | `CON` | `CON001-oauth-shared-flight-mutex-io` |
  | design-patterns | `DP` | `DP001-cursor-restore-generation` |
  | ffi | `FFI` | `FFI001-dm-proxy-catch-unwind` |
  | memory | `MEM` | `MEM006-preconnect-attributes-growth` |
  | performance | `PRF` | `PRF016-bound-fetch-diagsink-per-row` |
  | security | `SEC` | `SEC001-dismissed-alert-classifier-gap` |
  | testing | `TST` | `TST001-deadline-test-elapsed-bounds` |
  | wire | `WIR` | `WIR001-apikey-location-reserved-field` |
  | workflow | `WFL` | `WFL007-event-log-doc-producer-drift` |

  The number is shared with the matching audit ledger (`docs/audits/`): a
  ledger finding `ARC026` and a tracking item `ARC026-<slug>` are the same
  finding. New items take the lowest unused number in their category. The old
  `DEF-<date>-<slug>`, `DOC-<date>-<slug>`, `DOC<n>`, `G<n>`, `G<n>-<m>`,
  `G<n>-X<m>`, `FL<n>`, compliance round-based IDs (`C4-<n>`, `C<n>`,
  `C14-1`), and short audit prefixes are renamed in 2027-01; see
  `docs/tracking/id-migration-2027-01.md`.
- `kind` (required): `def`, `grooming`, `issue`, or the legacy `task` (kept for
  queue self-test fixtures; no current item uses it). `issue` is a tracked issue
  from any inlet (an accepted audit finding from a
  `docs/audits/*/agreed-findings.md` ledger, a GitHub issue, a scan finding, a grill
  question, or an operator note); `grooming` is a Grok-review grooming finding.
  `kind` records provenance only; the id uses the item's category code like
  every other item.
- `state` (required): `open`, `pending`, `doing`, `deferred`, `blocked`,
  `disputed`, `accepted`, `resolved`, or `wontfix` (the checker accepts all
  nine; current items use `resolved`, `wontfix`, `deferred`, and `doing`).
  `resolved` and `wontfix` are terminal.
- `status_text` (optional): the human-readable status line
  (for example `resolved (2026-12-24, won't-do)`). It must agree with `state`:
  terminal states start with `resolved`/`implemented`/`superseded`/`retired`,
  `accepted` starts with `accepted`, and active states start with `open`.
  When omitted, the view uses `state`.
- `title` (required): one line.
- `date` (required): item date, `YYYY-MM-DD`.
- `track` (required): the item's category, one of the 13 codes in the table
  above (`architecture`, `docs`, `ci`, `compliance`, `concurrency`,
  `design-patterns`, `ffi`, `memory`, `performance`, `security`, `testing`,
  `wire`, `workflow`).
- `order` (optional): archive order within the date; lower sorts first.
- `priority` (`high`/`medium`/`low`), `effort` (`S`/`M`/`L`), `rationale`,
  `evidence`, `action`: the verdict. Every non-terminal item must carry all
  five. Terminal items may omit them.
- `summary` (optional): the condensed `- Needed:` line; when omitted the
  body's `- Needed:` bullet is used.
- `source` (optional): the inlet that proposed the item.
- `plan` (optional): the transient sprint/plan id that selects the item.
- `updated` (optional): last edit date.

The body keeps the full record: `- Function:`, `- Found by:`, `- Observed:`,
`- Expected:`, `- Needed:`, and any `- Resolved (...)` or `- Progress` bullets.
`- Task:` and `- PR:` in the body are durable links; the checker validates
them against the local queue and merged PRs. A queue task's id is its tracking
item id, so a task whose id equals the item id is linked implicitly; the
`task` column is only needed for legacy synthetic task ids.

A grouped queue task lists the child item ids it closes in its `closes` array
(any kind). The parent item and its children stay open until the task
completes; the PR that closes the task closes the parent and every child. The
backlog dashboard hides covered children under the parent row and uses the
highest priority among the parent and its children.

## Workflow

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates the store.

1. Edit or add an item under `docs/tracking/items/<YYYY-MM>/`.
2. Run `.\scripts\update-tracking.ps1` to regenerate the view.
3. Run `.\scripts\check-tracking.ps1` (or `-SkipQueue` without a local queue).
4. Commit the item and the regenerated view together.

Spec-vs-capture conflicts are recorded the same way. The ODBC reference decides
behavior and SQLSTATEs; a capture is the oracle only where the reference is
silent or explicitly driver-defined. A contradicting capture stays in the
baseline as a documented deviation and may be an explicit `PENDING_REPLAY`
entry, never the host expectation. Record the deviation and proceed; escalate
only when the reference is genuinely ambiguous. Never change a capture or
driver behavior to resolve an item silently.

Classify the conflict before acting:

- **(a)** The reference states a rule and the host follows a contradicting
  capture: flip the host to the reference, keep the capture as a documented
  deviation.
- **(b)** The reference is silent or explicitly driver-defined (or the host
  already follows the reference and the capture is the deviation): no change,
  the capture stays.
- **(c)** The reference text is genuinely ambiguous (two passages conflict, or
  a precondition has no defined outcome): record the exact question and the
  page text and decide before changing behavior.

Close an item in the same PR that completes its linked task: set `state` to
`resolved` or `wontfix`, update `status_text` (for example
`resolved (2026-12-27, task <id>)`), add a `- Resolved (...)` bullet to the
body, and regenerate the view. A grouped task closes its parent item and every
item in its `closes` array. The queue runner records the `- PR: #NNNN` link
(and `PR #NNNN` in `status_text`) in the closed items after it opens the PR,
because the PR number does not exist when the architect closes the items.
A PR merged outside the queue runner never reaches delivery; run
`.\scripts\backfill-tracking-pr-links.ps1 -Pr <n>` (or `-FromQueue`) to record
its link in the closed items it names. Never edit a generated view directly.

## Grooming

`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button) runs the
deterministic scan, then the `backlog-audit` skill. The audit writes verdicts
onto the items and adds grooming findings as items with `kind: grooming`,
categorized and numbered like any other item; it never edits code
and adds queue tasks only through `scripts/queue-control.ps1 -AddTask`. Its
commit contains only the item store and the generated view.
`scripts/check-tracking.ps1` enforces the store and view invariants in the
gate and CI, including the cumulative-ledger guard (`-BaselineRef`).

## Checks

`scripts/update-tracking.ps1` and `scripts/check-tracking.ps1` are thin entry
points; the functions live in `scripts/tracking/` (`lib.ps1`, `update.ps1`,
`check.ps1`).

`scripts/check-tracking.ps1` fails when a `- PR:` names a merged PR and the
item is non-terminal, and when a non-terminal item's `- Task:` names only done
tasks. It warns when a done task mentions a non-terminal item that no open
`- Task:` link covers.

```powershell
.\scripts\update-tracking.ps1
.\scripts\check-tracking.ps1
.\scripts\check-tracking.ps1 -SkipQueue
.\scripts\check-tracking.ps1 -BaselineRef origin/main
.\scripts\check-tracking.ps1 -SelfTest
```
