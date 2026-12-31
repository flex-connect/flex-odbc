<#
.SYNOPSIS
Record PR links in closed tracking items for pull requests merged outside the queue runner.

.DESCRIPTION
The queue runner records `- PR: #NNNN` in the closed tracking items after it
opens the PR (`Update-TrackingPrLink`). A pull request merged out of band never
goes through delivery, so its items keep no PR link. This script backfills the
link for terminal (`resolved`/`wontfix`) items that have no `- PR:` yet.

Sources:

  * `-Pr <int[]>` — read the pull requests from GitHub with `gh pr view`;
  * `-PrJson <path>` — read pull request objects from a JSON file (offline);
  * `-FromQueue` — read done tasks with a `pr` from the local queue
    (`.local/queue/tasks.json`, or `-QueuePath`).

Matching:

  * a done queue task whose id or `closes` names the item links the task's PR
    (and records `- Task: <taskId>` when the task id differs from the item id);
  * otherwise a merged PR whose title, body, or head branch names the item id
    as a whole token links the PR; when several PRs match, the earliest merged
    one wins.

The script rewrites the item files, regenerates the views with
`scripts/update-tracking.ps1`, and validates with `scripts/check-tracking.ps1
-SkipQueue`. On failure it restores every file it touched. It does not commit;
review the diff and commit the result.

.EXAMPLE
.\scripts\backfill-tracking-pr-links.ps1 -Pr 1200,1185
.\scripts\backfill-tracking-pr-links.ps1 -FromQueue -DryRun
.\scripts\backfill-tracking-pr-links.ps1 -PrJson .local\prs.json
.\scripts\backfill-tracking-pr-links.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [int[]]$Pr = @(),
    [string]$PrJson = '',
    [switch]$FromQueue,
    [switch]$DryRun,
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$QueuePath = '',
    [string]$Today = '',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

. (Join-Path $PSScriptRoot 'tracking\lib.ps1')
. (Join-Path $PSScriptRoot 'tracking\check.ps1')

function Get-BackfillPrEntries {
    param([int[]]$Numbers, [string]$JsonPath)

    $entries = [System.Collections.Generic.List[object]]::new()
    if ($JsonPath) {
        $raw = Get-Content -LiteralPath $JsonPath -Raw
        $parsed = $raw | ConvertFrom-Json
        foreach ($p in @($parsed)) {
            if ($null -eq $p) { continue }
            $entries.Add([pscustomobject]@{
                    Number      = [int]$p.number
                    Title       = [string]$p.title
                    Body        = [string]$p.body
                    HeadRefName = [string]$p.headRefName
                    MergedAt    = [string]$p.mergedAt
                    State       = [string]$p.state
                })
        }
    }
    foreach ($n in @($Numbers)) {
        $json = & gh pr view $n --json number,title,body,headRefName,mergedAt,state 2>$null
        if ($LASTEXITCODE -ne 0 -or -not $json) {
            throw ("gh pr view {0} failed" -f $n)
        }
        $p = ($json | Out-String) | ConvertFrom-Json
        $entries.Add([pscustomobject]@{
                Number      = [int]$p.number
                Title       = [string]$p.title
                Body        = [string]$p.body
                HeadRefName = [string]$p.headRefName
                MergedAt    = [string]$p.mergedAt
                State       = [string]$p.state
            })
    }
    return @($entries | Where-Object { $_.Number -gt 0 -and ($_.State -eq '' -or $_.State -eq 'MERGED') })
}

function Get-BackfillQueueMap {
    param([string]$Path)

    $map = @{}
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return $map }
    $queue = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    foreach ($task in @($queue.tasks)) {
        if ($null -eq $task) { continue }
        if ([string]$task.status -ne 'done') { continue }
        if (-not $task.PSObject.Properties['pr'] -or -not $task.pr) { continue }
        $prNumber = 0
        if (-not [int]::TryParse(([string]$task.pr).TrimStart('#'), [ref]$prNumber) -or $prNumber -le 0) { continue }
        $taskId = [string]$task.id
        $ids = [System.Collections.Generic.List[string]]::new()
        if ($taskId) { $ids.Add($taskId) }
        foreach ($closeId in @(Get-TrackingTaskCloses -Task $task)) {
            if (-not $ids.Contains($closeId)) { $ids.Add($closeId) }
        }
        foreach ($id in $ids) {
            if (-not $map.ContainsKey($id)) {
                $map[$id] = [pscustomobject]@{ TaskId = $taskId; Pr = $prNumber }
            }
        }
    }
    return $map
}

function Find-BackfillPrForItem {
    param([string]$ItemId, $PrEntries)

    $pattern = '(?<![A-Za-z0-9_-])' + [regex]::Escape($ItemId) + '(?![A-Za-z0-9_-])'
    $hits = @()
    foreach ($entry in @($PrEntries)) {
        $haystack = @($entry.Title, $entry.Body, $entry.HeadRefName) -join "`n"
        if ([regex]::IsMatch($haystack, $pattern, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
            $hits += $entry
        }
    }
    if ($hits.Count -eq 0) { return $null }
    $sorted = @($hits | Sort-Object @{ Expression = { if ($_.MergedAt) { $_.MergedAt } else { '9999-12-31T23:59:59Z' } } }, @{ Expression = { $_.Number } })
    return $sorted[0]
}

function Invoke-TrackingPrLinkBackfill {
    param(
        [string]$RepoRoot,
        [int[]]$Pr = @(),
        [string]$PrJson = '',
        [switch]$FromQueue,
        [switch]$DryRun,
        [string]$QueuePath = '',
        [string]$Today = ''
    )

    $result = [pscustomobject]@{ Ok = $true; Changed = @(); Detail = '' }
    if (-not $Today) { $Today = [DateTime]::UtcNow.ToString('yyyy-MM-dd') }
    $prEntries = @(Get-BackfillPrEntries -Numbers $Pr -JsonPath $PrJson)
    $queueMap = @{}
    if ($FromQueue) {
        $resolvedQueue = Resolve-TrackingQueuePath -RepoRoot $RepoRoot -Explicit $QueuePath
        if (-not $resolvedQueue) {
            $result.Ok = $false
            $result.Detail = 'queue file not found'
            return $result
        }
        $queueMap = Get-BackfillQueueMap -Path $resolvedQueue
    }
    try {
        $items = @(Get-TrackingItems -Root $RepoRoot)
    } catch {
        $result.Ok = $false
        $result.Detail = 'tracking store is invalid: ' + $_.Exception.Message
        return $result
    }
    $utf8 = [System.Text.UTF8Encoding]::new($false)
    $originals = @{}
    $changed = [System.Collections.Generic.List[string]]::new()
    foreach ($item in $items) {
        if ($script:TrackingTerminalStates -notcontains $item.State) { continue }
        if (@(Get-TrackingPrNumbers -Item $item).Count -gt 0) { continue }
        $prNumber = 0
        $taskId = ''
        if ($queueMap.ContainsKey($item.Id)) {
            $prNumber = [int]$queueMap[$item.Id].Pr
            $taskId = [string]$queueMap[$item.Id].TaskId
        } else {
            $match = Find-BackfillPrForItem -ItemId $item.Id -PrEntries $prEntries
            if ($match) { $prNumber = [int]$match.Number }
        }
        if ($prNumber -le 0) { continue }
        $text = [System.IO.File]::ReadAllText($item.Path)
        $newText = Add-TrackingPrLink -Text $text -ItemId $item.Id -TaskId $taskId -PrNumber $prNumber -Today $Today
        if ($newText -eq $text) { continue }
        $changed.Add(('{0} -> PR #{1}' -f $item.Id, $prNumber))
        if (-not $DryRun) {
            $originals[$item.Path] = $text
            [System.IO.File]::WriteAllText($item.Path, $newText, $utf8)
        }
    }
    if ($changed.Count -eq 0) {
        $result.Detail = 'no tracking items to update'
        return $result
    }
    if ($DryRun) {
        $result.Changed = @($changed)
        $result.Detail = 'dry run: ' + (@($changed) -join '; ')
        return $result
    }

    $csvPath = Join-Path $RepoRoot 'docs\tracking\items.csv'
    $openPath = Join-Path $RepoRoot 'docs\deferred\open.md'
    $archiveDir = Join-Path $RepoRoot 'docs\deferred\archive'
    $viewOriginals = @{}
    foreach ($p in @($csvPath, $openPath)) {
        if (Test-Path -LiteralPath $p) { $viewOriginals[$p] = [System.IO.File]::ReadAllText($p) }
    }
    if (Test-Path -LiteralPath $archiveDir) {
        foreach ($f in @(Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
            $viewOriginals[$f.FullName] = [System.IO.File]::ReadAllText($f.FullName)
        }
    }
    $restore = {
        foreach ($p in $originals.Keys) { [System.IO.File]::WriteAllText($p, $originals[$p], $utf8) }
        foreach ($p in $viewOriginals.Keys) { [System.IO.File]::WriteAllText($p, $viewOriginals[$p], $utf8) }
        if (Test-Path -LiteralPath $archiveDir) {
            foreach ($f in @(Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
                if (-not $viewOriginals.ContainsKey($f.FullName)) { Remove-Item -LiteralPath $f.FullName -Force }
            }
        }
    }
    $updateScript = Join-Path $PSScriptRoot 'update-tracking.ps1'
    $checkScript = Join-Path $PSScriptRoot 'check-tracking.ps1'
    $global:LASTEXITCODE = 0
    $updateOut = @(& $updateScript -Root $RepoRoot *>&1)
    if ($LASTEXITCODE -ne 0) {
        & $restore
        $result.Ok = $false
        $result.Detail = 'update-tracking failed: ' + ((@($updateOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return $result
    }
    $global:LASTEXITCODE = 0
    $checkOut = @(& $checkScript -Root $RepoRoot -SkipQueue *>&1)
    if ($LASTEXITCODE -ne 0) {
        & $restore
        $result.Ok = $false
        $result.Detail = 'check-tracking failed: ' + ((@($checkOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return $result
    }
    $result.Changed = @($changed)
    $result.Detail = 'recorded PR links: ' + (@($changed) -join '; ')
    return $result
}

function Invoke-BackfillSelfTests {
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-backfill-' + [guid]::NewGuid().ToString('N'))
    $utf8 = [System.Text.UTF8Encoding]::new($false)
    $failures = [System.Collections.Generic.List[string]]::new()
    function Assert-Backfill([bool]$Condition, [string]$Name, [string]$Message) {
        if ($Condition) { Write-Host ("PASS {0}" -f $Name) }
        else { $failures.Add(("{0}: {1}" -f $Name, $Message)); Write-Host ("FAIL {0}: {1}" -f $Name, $Message) -ForegroundColor Red }
    }
    function Write-Item([string]$Root, [string]$Id, [string]$State, [string]$Body) {
        $dir = Join-Path $Root 'docs\tracking\items\2026-12'
        New-Item -ItemType Directory -Path $dir -Force | Out-Null
        $status = if ($State -eq 'resolved') { 'resolved (2026-12-30, task ' + $Id + ')' } else { 'open (2026-12-30)' }
        $verdict = ''
        if ($State -ne 'resolved') {
            $verdict = "priority: medium`neffort: S`nrationale: test`nevidence: test`naction: test`n"
        }
        $text = @"
---
id: $Id
kind: task
state: $State
status_text: $status
title: Item $Id
date: 2026-12-30
track: test
updated: 2026-12-30
${verdict}---

$Body
"@
        [System.IO.File]::WriteAllText((Join-Path $dir ($Id + '.md')), $text + "`n", $utf8)
    }
    try {
        New-Item -ItemType Directory -Path $temp -Force | Out-Null
        $repo = Join-Path $temp 'repo'
        New-Item -ItemType Directory -Path $repo -Force | Out-Null
        Write-Item $repo 'A-1' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'B-2' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'C-3' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'D-4' 'open' "- Evidence: pending."
        Write-Item $repo 'E-5' 'resolved' "- PR: #5`n- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'F-6' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'G-7' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $repo *>&1 | Out-Null
        $prs = @(
            [pscustomobject]@{ number = 10; title = 'Fix A-1 thing'; body = ''; headRefName = 'fix/a'; mergedAt = '2026-12-30T10:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 12; title = 'Later B-2'; body = ''; headRefName = 'fix/b2'; mergedAt = '2026-12-30T12:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 11; title = 'Earlier B-2'; body = ''; headRefName = 'fix/b1'; mergedAt = '2026-12-30T09:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 13; title = 'Unrelated'; body = ''; headRefName = 'fix/F-6'; mergedAt = '2026-12-30T11:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 14; title = 'Open D-4'; body = ''; headRefName = 'fix/d'; mergedAt = ''; state = 'OPEN' }
        )
        $prJson = Join-Path $temp 'prs.json'
        [System.IO.File]::WriteAllText($prJson, ($prs | ConvertTo-Json -Depth 4), $utf8)
        $queue = @{ tasks = @(
                @{ id = 'T-C'; status = 'done'; pr = 20; closes = @('C-3') }
            ) }
        $queuePath = Join-Path $temp 'tasks.json'
        [System.IO.File]::WriteAllText($queuePath, ($queue | ConvertTo-Json -Depth 4), $utf8)

        $dry = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -DryRun -Today '2026-12-31'
        Assert-Backfill ($dry.Ok -and $dry.Changed.Count -eq 4) 'backfill-dry-run' ("expected 4 planned changes, got {0}: {1}" -f $dry.Changed.Count, $dry.Detail)
        Assert-Backfill (-not ([System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\A-1.md')) -match '- PR:')) 'backfill-dry-run' 'dry run must not write files'

        $run = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -Today '2026-12-31'
        Assert-Backfill ($run.Ok -and $run.Changed.Count -eq 4) 'backfill-apply' ("expected 4 changes, got {0}: {1}" -f $run.Changed.Count, $run.Detail)
        $a = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\A-1.md'))
        Assert-Backfill ($a -match '(?m)^- PR: #10$' -and $a -match 'status_text: resolved \(2026-12-30, task A-1, PR #10\)' -and $a -match '(?m)^updated: 2026-12-31$') 'backfill-title-match' 'A-1 should link PR #10'
        $b = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\B-2.md'))
        Assert-Backfill ($b -match '(?m)^- PR: #11$') 'backfill-earliest-merged' 'B-2 should link the earliest merged PR #11'
        $c = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\C-3.md'))
        Assert-Backfill ($c -match '(?m)^- Task: T-C$' -and $c -match '(?m)^- PR: #20$') 'backfill-queue-match' 'C-3 should link task T-C and PR #20'
        $d = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\D-4.md'))
        Assert-Backfill ($d -notmatch '- PR:') 'backfill-open-untouched' 'open item D-4 must stay untouched'
        $e = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\E-5.md'))
        Assert-Backfill ($e -match '(?m)^- PR: #5$' -and $e -notmatch '#10') 'backfill-existing-untouched' 'E-5 must keep its existing PR link'
        $f = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\F-6.md'))
        Assert-Backfill ($f -match '(?m)^- PR: #13$') 'backfill-branch-match' 'F-6 should link PR #13 by branch name'
        $g = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\G-7.md'))
        Assert-Backfill ($g -notmatch '- PR:') 'backfill-unmatched-untouched' 'G-7 must stay untouched'
        $csv = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items.csv'))
        Assert-Backfill ($csv -match '#10' -and $csv -match '#20') 'backfill-views' 'items.csv should carry the recorded PR links'
        $again = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -Today '2026-12-31'
        Assert-Backfill ($again.Ok -and $again.Changed.Count -eq 0) 'backfill-idempotent' 'second run must change nothing'

        $badRepo = Join-Path $temp 'bad'
        New-Item -ItemType Directory -Path $badRepo -Force | Out-Null
        Write-Item $badRepo 'A-1' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        $badDir = Join-Path $badRepo 'docs\tracking\items\2026-12'
        $badItem = @"
---
id: BAD-1
kind: task
state: open
status_text: open (2026-12-30)
title: Missing verdict
date: 2026-12-30
track: test
updated: 2026-12-30
---

- Evidence: pending.
"@
        [System.IO.File]::WriteAllText((Join-Path $badDir 'BAD-1.md'), $badItem + "`n", $utf8)
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $badRepo *>&1 | Out-Null
        $before = [System.IO.File]::ReadAllText((Join-Path $badDir 'A-1.md'))
        $bad = Invoke-TrackingPrLinkBackfill -RepoRoot $badRepo -PrJson $prJson -Today '2026-12-31'
        Assert-Backfill (-not $bad.Ok) 'backfill-check-failure' 'a failing tracking check must fail the backfill'
        $after = [System.IO.File]::ReadAllText((Join-Path $badDir 'A-1.md'))
        Assert-Backfill ($after -eq $before) 'backfill-check-failure' 'a failed check must restore the item file'
    } finally {
        if (Test-Path -LiteralPath $temp) { Remove-Item -LiteralPath $temp -Recurse -Force }
    }
    if ($failures.Count -gt 0) {
        throw ("backfill self-test failed: {0}" -f ($failures -join '; '))
    }
    Write-Host 'backfill self-test: all passed'
}

if ($SelfTest) {
    Invoke-BackfillSelfTests
    exit 0
}

$outcome = Invoke-TrackingPrLinkBackfill -RepoRoot $Root -Pr $Pr -PrJson $PrJson -FromQueue ([bool]$FromQueue) -DryRun ([bool]$DryRun) -QueuePath $QueuePath -Today $Today
if (-not $outcome.Ok) {
    Write-Host ("backfill-tracking-pr-links: error: {0}" -f $outcome.Detail) -ForegroundColor Red
    exit 1
}
Write-Host ("backfill-tracking-pr-links: {0}" -f $outcome.Detail)
