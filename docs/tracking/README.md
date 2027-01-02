# Tracking

One canonical item store, a generated view, and transient inlets.

## Model

- **Inlets** propose candidates: audit ledgers (`docs/audits/*/agreed-findings.md`),
  GitHub issues, the backlog scan (`tools/backlog-dashboard/backlog_scan.py`),
  ADR grill open questions, and operator notes. An inlet never owns state; when
  accepted, record an item and link the inlet in `source`.
- **Items** are the canonical store: one file per item under
  `docs/tracking/items/<YYYY-MM>/<id>.md`, bucketed by the item's `date` month.
  Git is the store; no external service is needed.
- **Views** are generated and never edited by hand: `docs/tracking/items.csv`;
  old deferred views are archived under `docs/archive/deferred/`.
- **Sprint views** are transient: a dated plan under `.local/plans/` (for
  example the PT table) selects items for a wave; it never owns state.
- **GitHub issues** are an optional inlet/outlet mirror, never the store: a
  local agent must read and update tracking offline. Only the architect files
  issues, in a batch the user approves.

## Item file

`docs/tracking/items/<YYYY-MM>/<id>.md` is frontmatter between `---` lines,
then markdown bullets. The bucket directory is the `date` month; the checker
fails when they disagree.

Example frontmatter: `id`, `kind`, `state`, `status_text`, `title`, `date`,
`track`, `priority`, `effort`, `rationale`, `evidence`, `action`.

Fields:

- `id` (required): stable, never reused. Format `<CODE><NNN>-<slug>`: category
  code, three-digit zero-padded number, lowercase kebab-case slug. `DP` and
  `CI` are two-letter codes; the rest are three letters. File name is `<id>.md`.
  The number is shared with the matching audit ledger (`docs/audits/`): ledger
  finding `ARC026` and item `ARC026-<slug>` are the same finding. New items take
  the next unused number in their category. Old ID forms were renamed in
  2027-01; see `docs/tracking/id-migration-2027-01.md`.
  Categories (`track` → code): `architecture` `ARC`, `docs` `DOC`, `ci` `CI`,
  `compliance` `CMP`, `concurrency` `CON`, `design-patterns` `DP`, `ffi` `FFI`,
  `memory` `MEM`, `performance` `PRF`, `security` `SEC`, `testing` `TST`,
  `wire` `WIR`, `workflow` `WFL`.
- `kind` (required): `def`, `grooming`, `issue`, or legacy `task` (queue
  self-test fixtures only; no current item uses it). `issue` is a tracked issue
  from any inlet; `grooming` is a backlog-audit finding. `kind` is provenance
  only; the id uses the category code.
- `state` (required): `open`, `pending`, `doing`, `deferred`, `blocked`,
  `disputed`, `accepted`, `resolved`, or `wontfix` (the checker accepts all
  nine; current items use `open`, `deferred`, `resolved`, and `wontfix`).
  `resolved` and `wontfix` are terminal.
- `status_text` (optional): human-readable status line (for example
  `resolved (2026-12-24, won't-do)`). It must agree with `state`: terminal
  states start with `resolved`/`implemented`/`superseded`/`retired`, `accepted`
  with `accepted`, active states with `open`. When omitted, the backlog scan
  uses `state`.
- `title` (required): one line. `date` (required): `YYYY-MM-DD`.
- `track` (required): one of the 13 categories above. `order` (optional):
  parsed but unused.
- `priority` (`high`/`medium`/`low`), `effort` (`S`/`M`/`L`), `rationale`,
  `evidence`, `action`: the verdict; every non-terminal item carries all five.
- `summary` (optional): condensed one-line text; parsed but not rendered in the
  view. `source` (optional): the inlet that proposed the item. `plan`
  (optional): the transient sprint/plan id. `updated` (optional): last edit
  date.

The body keeps the full record: `- Function:`, `- Found by:`, `- Observed:`,
`- Expected:`, `- Needed:`, and any `- Resolved (...)` or `- Progress` bullets.
`- Task:` and `- PR:` are durable links validated against the local queue and
merged PRs; a queue task's id is its tracking item id, so a task whose id equals
the item id is linked implicitly (the `task` column is only for legacy synthetic
task ids).

Grouped queue tasks and their `closes` array are described in
[queue-commands.md](../developer/queue-commands.md#grouped-tasks-and-closes).

## Workflow

Any role (tester, coder, reviewer, architect) may add an item; the architect
curates the store.

1. Edit or add an item under `docs/tracking/items/<YYYY-MM>/`.
2. Run `.\scripts\update-tracking.ps1` to regenerate the view.
3. Run `.\scripts\check-tracking.ps1` (or `-SkipQueue` without a local queue).
4. Commit the item and the regenerated view together.

Spec-vs-capture conflicts are recorded the same way; the precedence rule is in
[CLAUDE.md](../../CLAUDE.md) and
[docs/test-specs/README.md](../test-specs/README.md). Record a documented
deviation in the item.

Close an item in the same PR that completes its linked task; the closure
procedure and grouped-task rules are in
[queue-commands.md](../developer/queue-commands.md#grouped-tasks-and-closes).
The queue runner records the `- PR: #NNNN` link after it opens the PR; a PR
merged outside the queue runner needs
`.\scripts\backfill-tracking-pr-links.ps1 -Pr <n>` (or `-FromQueue`). Never
edit a generated view directly.

## Grooming and checks

`.\scripts\backlog-audit.ps1` (or the dashboard's **Groom** button) runs the
deterministic scan, then the `backlog-audit` skill. `scripts/update-tracking.ps1`
and `scripts/check-tracking.ps1` are thin entry points over `scripts/tracking/`
(`lib.ps1`, `update.ps1`, `check.ps1`). The audit, the store and view invariants,
and the check flags are in
[docs/developer/queue-commands.md](../developer/queue-commands.md#backlog-audit-grooming).
