<#
.SYNOPSIS
Check the canonical tracking item store and its generated views.

.DESCRIPTION
Runs in the gate and in CI. The docs checks need only the repository:

  * every `docs/tracking/items/<YYYY-MM>/<id>.md` has valid frontmatter: id,
    kind, state, title, date, track, and a consistent `status_text`;
  * the item sits in the month bucket of its `date`;
  * every non-terminal item carries a verdict: Priority (`high`/`medium`/`low`),
    Effort (`S`/`M`/`L`), rationale, evidence, and an action or trigger;
  * item ids are unique and the file name matches the id;
  * the generated views (`docs/tracking/items.csv`,
    `docs/deferred/open.md`, `docs/deferred/archive/*.md`) match the store;
    run `.\scripts\update-tracking.ps1` after editing an item;
  * with `-BaselineRef`, every item id present at that ref is still present
    (the cumulative-ledger guard; before the migration it reads the legacy
    archive, open.md, and backlog-audit.md).

When the local queue is available (`.local/queue/tasks.json` in the checkout
or in the primary checkout of a linked worktree), the queue checks also run.
`-TaskId` scopes those live-queue and merged-PR checks to the items that task
owns (`id`, `closes`, or `- Task:`) or changed since `-BaselineRef`. Store,
frontmatter, view, and baseline-id checks still cover the whole checkout.
Unrelated queue or main drift must not fail a task gate. CI on main keeps the
full docs check with `-SkipQueue`.

  * a non-terminal item whose `- Task:` names a missing task is an error;
  * a non-terminal item whose `- Task:` names only done task(s) is an error
    (close the item in the same PR that completes the task); a queue task whose
    id equals the item id is linked implicitly;
  * a non-terminal item whose `- PR:` names a merged pull request is an error;
  * a done task whose `closes` array lists a non-terminal item (any kind) is an
    error, and a `closes` entry that is not a tracking item id is an error;
  * a non-terminal item whose id is named in a done task's goal, notes, or
    title is a warning when no open `- Task:` link covers it;
  * an open task that names a terminal DEF is a warning.

Use `-SkipQueue` to run only the docs checks (CI has no local queue).
`-RequireAllOpen` is kept for the backlog-audit wrapper: it requires every
non-terminal item to carry a verdict (the default check already does).

.EXAMPLE
.\scripts\check-tracking.ps1
.\scripts\check-tracking.ps1 -SkipQueue
.\scripts\check-tracking.ps1 -BaselineRef origin/main
.\scripts\check-tracking.ps1 -SelfTest
.\scripts\check-tracking.ps1 -TaskId G3-3 -BaselineRef origin/main
#>
[CmdletBinding()]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$QueuePath = '',
    [switch]$SkipQueue,
    [switch]$RequireAllOpen,
    [string]$BaselineRef = '',
    [string]$TaskId = '',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'tracking\lib.ps1')
. (Join-Path $PSScriptRoot 'tracking\check.ps1')

if ($SelfTest) {
    Invoke-TrackingSelfTests
    exit 0
}

$result = Invoke-TrackingCheck -RepoRoot $Root -QueuePath $QueuePath -SkipQueue ([bool]$SkipQueue) -RequireAllOpen ([bool]$RequireAllOpen) -BaselineRef $BaselineRef -TaskId $TaskId
foreach ($warning in $result.Warnings) {
    Write-Host ("check-tracking: warning: {0}" -f $warning) -ForegroundColor Yellow
}
if ($result.Errors.Count -gt 0) {
    foreach ($errorItem in $result.Errors) {
        Write-Host ("check-tracking: error: {0}" -f $errorItem) -ForegroundColor Red
    }
    Write-Host ("check-tracking: {0} error(s), {1} warning(s)" -f $result.Errors.Count, $result.Warnings.Count)
    exit 1
}
Write-Host ("check-tracking: ok ({0} warning(s))" -f $result.Warnings.Count)
