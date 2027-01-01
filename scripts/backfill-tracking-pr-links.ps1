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
  * otherwise a merged PR whose title (case-sensitive) or head branch
    (case-insensitive) names the item id as a whole token links the PR; when
    several PRs match, the earliest merged one wins. The PR body is not
    searched: ids can appear in unrelated prose.

Items that already carry a `- PR:` line are left unchanged, even when the
existing link is wrong; fix a wrong link by hand.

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

function ConvertTo-BackfillPrEntry {
    param($Pr)

    $mergedAt = ''
    if ($Pr.PSObject.Properties['mergedAt'] -and $null -ne $Pr.mergedAt) {
        if ($Pr.mergedAt -is [datetime]) { $mergedAt = $Pr.mergedAt.ToUniversalTime().ToString('o') }
        else { $mergedAt = [string]$Pr.mergedAt }
    }
    $state = ''
    if ($Pr.PSObject.Properties['state'] -and $null -ne $Pr.state) { $state = ([string]$Pr.state).Trim().ToUpperInvariant() }
    $title = ''
    if ($Pr.PSObject.Properties['title'] -and $null -ne $Pr.title) { $title = [string]$Pr.title }
    $head = ''
    if ($Pr.PSObject.Properties['headRefName'] -and $null -ne $Pr.headRefName) { $head = [string]$Pr.headRefName }
    return [pscustomobject]@{
        Number      = [int]$Pr.number
        Title       = $title
        HeadRefName = $head
        MergedAt    = $mergedAt
        State       = $state
    }
}

function Get-BackfillPrEntries {
    param([int[]]$Numbers, [string]$JsonPath)

    $entries = [System.Collections.Generic.List[object]]::new()
    if ($JsonPath) {
        $raw = Get-Content -LiteralPath $JsonPath -Raw
        $parsed = $raw | ConvertFrom-Json
        foreach ($p in @($parsed)) {
            if ($null -eq $p) { continue }
            $entries.Add((ConvertTo-BackfillPrEntry -Pr $p))
        }
    }
    foreach ($n in @($Numbers)) {
        $json = & gh pr view $n --json number,title,headRefName,mergedAt,state 2>$null
        if ($LASTEXITCODE -ne 0 -or -not $json) {
            throw ("gh pr view {0} failed" -f $n)
        }
        $p = ($json | Out-String) | ConvertFrom-Json
        $entries.Add((ConvertTo-BackfillPrEntry -Pr $p))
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
        # The queue stores the PR URL; accept a bare number or #number too.
        $prNumber = 0
        if (([string]$task.pr).Trim() -match '(\d+)\s*$') { $prNumber = [int]$Matches[1] }
        if ($prNumber -le 0) { continue }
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

    # Whole-token match: not preceded by an id character, not followed by an
    # alphanumeric (so WFL050-fixture-freeze-main-delivery does not match
    # WFL050-fixture-freeze-main-delivery0) or by -<digit> (so ARC910-g-one
    # does not match ARC910-g-one-2), but a hyphenated id may be followed by
    # -word in a branch name such as feat/wfl050-fixture-freeze-main-delivery.
    $pattern = '(?<![A-Za-z0-9-])' + [regex]::Escape($ItemId) + '(?![A-Za-z0-9])(?!-\d)'
    $hits = @()
    foreach ($entry in @($PrEntries)) {
        if ([regex]::IsMatch($entry.Title, $pattern) -or
            [regex]::IsMatch($entry.HeadRefName, $pattern, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) {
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
        if (-not $resolvedQueue -or -not (Test-Path -LiteralPath $resolvedQueue)) {
            $result.Ok = $false
            $result.Detail = 'queue file not found: ' + $(if ($resolvedQueue) { $resolvedQueue } else { $QueuePath })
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
    $viewOriginals = @{}
    $viewAbsent = @()
    if (Test-Path -LiteralPath $csvPath) { $viewOriginals[$csvPath] = [System.IO.File]::ReadAllText($csvPath) }
    else { $viewAbsent += $csvPath }
    $restore = {
        foreach ($p in $originals.Keys) { [System.IO.File]::WriteAllText($p, $originals[$p], $utf8) }
        foreach ($p in $viewOriginals.Keys) { [System.IO.File]::WriteAllText($p, $viewOriginals[$p], $utf8) }
        foreach ($p in $viewAbsent) {
            if (Test-Path -LiteralPath $p) { Remove-Item -LiteralPath $p -Force }
        }
    }
    $updateScript = Join-Path $PSScriptRoot 'update-tracking.ps1'
    $checkScript = Join-Path $PSScriptRoot 'check-tracking.ps1'
    $global:LASTEXITCODE = 0
    $updateOut = @()
    $updateFailed = $false
    try {
        $updateOut = @(& $updateScript -Root $RepoRoot *>&1)
        $updateFailed = $LASTEXITCODE -ne 0
    } catch {
        $updateOut = @($_.Exception.Message)
        $updateFailed = $true
    }
    if ($updateFailed) {
        & $restore
        $result.Ok = $false
        $result.Detail = 'update-tracking failed: ' + ((@($updateOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return $result
    }
    $global:LASTEXITCODE = 0
    $checkOut = @()
    $checkFailed = $false
    try {
        $checkOut = @(& $checkScript -Root $RepoRoot -SkipQueue *>&1)
        $checkFailed = $LASTEXITCODE -ne 0
    } catch {
        $checkOut = @($_.Exception.Message)
        $checkFailed = $true
    }
    if ($checkFailed) {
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
track: testing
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
        Write-Item $repo 'ARC901-a-one' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC902-b-two' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC903-c-three' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC904-d-four' 'open' "- Evidence: pending."
        Write-Item $repo 'ARC905-e-five' 'resolved' "- PR: #5`n- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC906-f-six' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC907-g-seven' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC908-h-eight' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC909-i-nine' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC911-k-eleven' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        Write-Item $repo 'ARC910-g-one' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $repo *>&1 | Out-Null
        $prs = @(
            [pscustomobject]@{ number = 10; title = 'Fix ARC901-a-one thing'; body = ''; headRefName = 'fix/a'; mergedAt = '2026-12-30T10:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 12; title = 'Later ARC902-b-two'; body = ''; headRefName = 'fix/b2'; mergedAt = '2026-12-30T12:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 11; title = 'Earlier ARC902-b-two'; body = ''; headRefName = 'fix/b1'; mergedAt = '2026-12-30T09:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 13; title = 'Unrelated'; body = ''; headRefName = 'fix/ARC906-f-six'; mergedAt = '2026-12-30T11:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 14; title = 'Open ARC904-d-four'; body = ''; headRefName = 'fix/d'; mergedAt = ''; state = 'OPEN' },
            [pscustomobject]@{ number = 15; title = 'Unrelated'; body = ''; headRefName = 'feat/arc908-h-eight-fixture-freeze'; mergedAt = '2026-12-30T13:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 16; title = 'Open ARC909-i-nine'; body = ''; headRefName = 'fix/i'; mergedAt = ''; state = 'OPEN' },
            [pscustomobject]@{ number = 17; title = 'Fix ARC910-g-one-2 thing'; body = ''; headRefName = 'fix/g12'; mergedAt = '2026-12-30T14:00:00Z'; state = 'MERGED' },
            [pscustomobject]@{ number = 18; title = 'Unrelated body'; body = 'Mentions ARC911-k-eleven only in prose.'; headRefName = 'fix/k'; mergedAt = '2026-12-30T15:00:00Z'; state = 'MERGED' }
        )
        $prJson = Join-Path $temp 'prs.json'
        [System.IO.File]::WriteAllText($prJson, ($prs | ConvertTo-Json -Depth 4), $utf8)
        $queue = @{ tasks = @(
                @{ id = 'T-C'; status = 'done'; pr = 'https://github.com/flex-connect/flex-odbc/pull/20'; closes = @('ARC903-c-three') }
            ) }
        $queuePath = Join-Path $temp 'tasks.json'
        [System.IO.File]::WriteAllText($queuePath, ($queue | ConvertTo-Json -Depth 4), $utf8)

        $dry = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -DryRun -Today '2026-12-31'
        Assert-Backfill ($dry.Ok -and $dry.Changed.Count -eq 5) 'backfill-dry-run' ("expected 5 planned changes, got {0}: {1}" -f $dry.Changed.Count, $dry.Detail)
        Assert-Backfill (-not ([System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC901-a-one.md')) -match '- PR:')) 'backfill-dry-run' 'dry run must not write files'

        $run = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -Today '2026-12-31'
        Assert-Backfill ($run.Ok -and $run.Changed.Count -eq 5) 'backfill-apply' ("expected 5 changes, got {0}: {1}" -f $run.Changed.Count, $run.Detail)
        $a = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC901-a-one.md'))
        Assert-Backfill ($a -match '(?m)^- PR: #10$' -and $a -match 'status_text: resolved \(2026-12-30, task ARC901-a-one, PR #10\)' -and $a -match '(?m)^updated: 2026-12-31$') 'backfill-title-match' 'ARC901-a-one should link PR #10'
        $b = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC902-b-two.md'))
        Assert-Backfill ($b -match '(?m)^- PR: #11$') 'backfill-earliest-merged' 'ARC902-b-two should link the earliest merged PR #11'
        $c = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC903-c-three.md'))
        Assert-Backfill ($c -match '(?m)^- Task: T-C$' -and $c -match '(?m)^- PR: #20$') 'backfill-queue-match' 'ARC903-c-three should link task T-C and PR #20'
        $d = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC904-d-four.md'))
        Assert-Backfill ($d -notmatch '- PR:') 'backfill-open-untouched' 'open item ARC904-d-four must stay untouched'
        $e = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC905-e-five.md'))
        Assert-Backfill ($e -match '(?m)^- PR: #5$' -and $e -notmatch '#10') 'backfill-existing-untouched' 'ARC905-e-five must keep its existing PR link'
        $f = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC906-f-six.md'))
        Assert-Backfill ($f -match '(?m)^- PR: #13$') 'backfill-branch-match' 'ARC906-f-six should link PR #13 by branch name'
        $g = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC907-g-seven.md'))
        Assert-Backfill ($g -notmatch '- PR:') 'backfill-unmatched-untouched' 'ARC907-g-seven must stay untouched'
        $h = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC908-h-eight.md'))
        Assert-Backfill ($h -match '(?m)^- PR: #15$') 'backfill-hyphen-branch-match' 'ARC908-h-eight should link PR #15 by hyphenated branch name'
        $i = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC909-i-nine.md'))
        Assert-Backfill ($i -notmatch '- PR:') 'backfill-open-pr-ignored' 'an open PR must not be linked'
        $k = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC911-k-eleven.md'))
        Assert-Backfill ($k -notmatch '- PR:') 'backfill-body-ignored' 'a PR body mention must not link'
        $g1 = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items\2026-12\ARC910-g-one.md'))
        Assert-Backfill ($g1 -notmatch '- PR:') 'backfill-short-id-boundary' 'ARC910-g-one must not match ARC910-g-one-2'
        $csv = [System.IO.File]::ReadAllText((Join-Path $repo 'docs\tracking\items.csv'))
        Assert-Backfill ($csv -match '#10' -and $csv -match '#20') 'backfill-views' 'items.csv should carry the recorded PR links'
        $again = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -PrJson $prJson -FromQueue -QueuePath $queuePath -Today '2026-12-31'
        Assert-Backfill ($again.Ok -and $again.Changed.Count -eq 0) 'backfill-idempotent' 'second run must change nothing'
        $missingQueue = Invoke-TrackingPrLinkBackfill -RepoRoot $repo -FromQueue -QueuePath (Join-Path $temp 'missing.json') -Today '2026-12-31'
        Assert-Backfill (-not $missingQueue.Ok) 'backfill-missing-queue' 'an explicit missing queue path must fail'

        $badRepo = Join-Path $temp 'bad'
        New-Item -ItemType Directory -Path $badRepo -Force | Out-Null
        Write-Item $badRepo 'ARC901-a-one' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        $badDir = Join-Path $badRepo 'docs\tracking\items\2026-12'
        $badItem = @"
---
id: ARC912-bad-one
kind: task
state: open
status_text: open (2026-12-30)
title: Missing verdict
date: 2026-12-30
track: testing
updated: 2026-12-30
---

- Evidence: pending.
"@
        [System.IO.File]::WriteAllText((Join-Path $badDir 'ARC912-bad-one.md'), $badItem + "`n", $utf8)
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $badRepo *>&1 | Out-Null
        $before = [System.IO.File]::ReadAllText((Join-Path $badDir 'ARC901-a-one.md'))
        $csvBefore = [System.IO.File]::ReadAllText((Join-Path $badRepo 'docs\tracking\items.csv'))
        $bad = Invoke-TrackingPrLinkBackfill -RepoRoot $badRepo -PrJson $prJson -Today '2026-12-31'
        Assert-Backfill (-not $bad.Ok) 'backfill-check-failure' 'a failing tracking check must fail the backfill'
        $after = [System.IO.File]::ReadAllText((Join-Path $badDir 'ARC901-a-one.md'))
        Assert-Backfill ($after -eq $before) 'backfill-check-failure' 'a failed check must restore the item file'
        $csvAfter = [System.IO.File]::ReadAllText((Join-Path $badRepo 'docs\tracking\items.csv'))
        Assert-Backfill ($csvAfter -eq $csvBefore) 'backfill-check-failure' 'a failed check must restore the views'

        # --- top-level switch binding ---------------------------------------
        $topRepo = Join-Path $temp 'top'
        New-Item -ItemType Directory -Path $topRepo -Force | Out-Null
        Write-Item $topRepo 'ARC913-top-one' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $topRepo *>&1 | Out-Null
        $topPrs = @(
            [pscustomobject]@{ number = 30; title = 'Fix ARC913-top-one thing'; body = ''; headRefName = 'fix/top'; mergedAt = '2026-12-30T10:00:00Z'; state = 'MERGED' }
        )
        $topPrJson = Join-Path $temp 'top-prs.json'
        [System.IO.File]::WriteAllText($topPrJson, ($topPrs | ConvertTo-Json -Depth 4), $utf8)
        $topQueue = Join-Path $temp 'top-tasks.json'
        [System.IO.File]::WriteAllText($topQueue, '{"version":1,"tasks":[]}', $utf8)
        & $PSCommandPath -Root $topRepo -PrJson $topPrJson -FromQueue -QueuePath $topQueue -Today '2026-12-31' *>&1 | Out-Null
        $topItem = [System.IO.File]::ReadAllText((Join-Path $topRepo 'docs\tracking\items\2026-12\ARC913-top-one.md'))
        Assert-Backfill ($topItem -match '(?m)^- PR: #30$') 'backfill-top-level-apply' 'top-level -FromQueue without -DryRun must write the PR link'

        $topDryRepo = Join-Path $temp 'top-dry'
        New-Item -ItemType Directory -Path $topDryRepo -Force | Out-Null
        Write-Item $topDryRepo 'ARC914-top-two' 'resolved' "- Resolved: 2026-12-30.`n- Evidence: done."
        & (Join-Path $PSScriptRoot 'update-tracking.ps1') -Root $topDryRepo *>&1 | Out-Null
        $topDryPrs = @(
            [pscustomobject]@{ number = 31; title = 'Fix ARC914-top-two thing'; body = ''; headRefName = 'fix/top2'; mergedAt = '2026-12-30T10:00:00Z'; state = 'MERGED' }
        )
        $topDryPrJson = Join-Path $temp 'top-dry-prs.json'
        [System.IO.File]::WriteAllText($topDryPrJson, ($topDryPrs | ConvertTo-Json -Depth 4), $utf8)
        & $PSCommandPath -Root $topDryRepo -PrJson $topDryPrJson -FromQueue -QueuePath $topQueue -DryRun -Today '2026-12-31' *>&1 | Out-Null
        $topDryItem = [System.IO.File]::ReadAllText((Join-Path $topDryRepo 'docs\tracking\items\2026-12\ARC914-top-two.md'))
        Assert-Backfill ($topDryItem -notmatch '- PR:') 'backfill-top-level-dry-run' 'top-level -DryRun must not write the PR link'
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

$outcome = Invoke-TrackingPrLinkBackfill -RepoRoot $Root -Pr $Pr -PrJson $PrJson -FromQueue:$FromQueue -DryRun:$DryRun -QueuePath $QueuePath -Today $Today
if (-not $outcome.Ok) {
    Write-Host ("backfill-tracking-pr-links: error: {0}" -f $outcome.Detail) -ForegroundColor Red
    exit 1
}
Write-Host ("backfill-tracking-pr-links: {0}" -f $outcome.Detail)
