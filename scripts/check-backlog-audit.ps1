<#
.SYNOPSIS
Check the cumulative backlog audit deliverable against the deferred log and queue.

.DESCRIPTION
Runs in the gate, in CI, and from `scripts/backlog-audit.ps1` after an audit
run. The deliverable is `docs/deferred/backlog-audit.md`; its
`## Current verdicts` table has one row per open DEF item and per grooming
finding (`G<n>`):

  | ID | Kind | Status | Priority | Effort | Rationale | Evidence | Action / Trigger | Task |

Checks:

  * every prior DEF and G id in the baseline is still present, with no
    duplicate ids;
  * every row has a valid status and non-empty evidence;
  * non-closed rows have a valid Priority (high/medium/low), Effort (S/M/L),
    and a one-line rationale;
  * `conditional`, `accepted`, `blocked`, `needs-human`, and `disputed` rows
    have a non-empty Action / Trigger;
  * `actionable` rows name a queue task that exists, and a DEF row's task
    matches the open item's `- Task:` field;
  * a `closed` DEF row is absent from `docs/deferred/open.md`, its archive
    entry is `resolved`, and the archive entry has a `- Resolved (` bullet;
  * a non-closed DEF row is present in `docs/deferred/open.md`;
  * with `-RequireAllOpen` (used by the audit wrapper), every open item in
    `docs/deferred/open.md` has a verdict row.

Use `-SkipQueue` when no local queue is available (CI). Use `-BaselineRef` for
a committed baseline (the gate passes the branch point) or `-BaselinePath` for
a snapshot the wrapper wrote before the audit.

.EXAMPLE
.\scripts\check-backlog-audit.ps1
.\scripts\check-backlog-audit.ps1 -SkipQueue
.\scripts\check-backlog-audit.ps1 -RequireAllOpen
.\scripts\check-backlog-audit.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$Deliverable = 'docs/deferred/backlog-audit.md',
    [string]$QueuePath = '',
    [string]$BaselineRef = 'HEAD',
    [string]$BaselinePath = '',
    [switch]$RequireAllOpen,
    [switch]$SkipQueue,
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

$script:DefIdPattern = 'DEF-\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*'
$script:VerdictStatuses = @('open', 'closed', 'actionable', 'conditional', 'accepted', 'blocked', 'needs-human', 'disputed')
$script:ActionStatuses = @('conditional', 'accepted', 'blocked', 'needs-human', 'disputed')
$script:Priorities = @('high', 'medium', 'low')
$script:Efforts = @('S', 'M', 'L')
$script:EmptyCell = @('', '-', '—', '–', 'n/a', 'N/A')

function Test-EmptyCell([string]$Value) {
    $trimmed = ([string]$Value).Trim()
    if (-not $trimmed) { return $true }
    return $script:EmptyCell -contains $trimmed
}

function Get-DeferredEntries([string]$Path) {
    $entries = [System.Collections.Generic.List[object]]::new()
    if (-not (Test-Path -LiteralPath $Path)) { return $entries }
    $current = $null
    foreach ($line in (Get-Content -LiteralPath $Path)) {
        if ($line -match '^###\s+(.*)$') {
            $head = $Matches[1].Trim()
            $parts = @($head -split ' — ')
            if ($parts.Count -ge 3) {
                $id = $parts[0].Trim()
                $state = $parts[-1].Trim()
                $title = ($parts[1..($parts.Count - 2)] -join ' — ').Trim()
            } elseif ($parts.Count -eq 2) {
                $id = $parts[0].Trim()
                $state = 'open'
                $title = $parts[1].Trim()
            } else {
                $id = $parts[0].Trim()
                $state = 'open'
                $title = ''
            }
            $current = [pscustomobject]@{
                Id     = $id
                Title  = $title
                State  = $state
                Fields = @{}
                Body   = [System.Collections.Generic.List[string]]::new()
            }
            $entries.Add($current)
        } elseif ($null -ne $current) {
            $current.Body.Add($line)
            if ($line -match '^- ([A-Za-z ]+):\s*(.*)$') {
                $current.Fields[$Matches[1].Trim().ToLowerInvariant()] = $Matches[2].Trim()
            }
        }
    }
    $entries
}

function Get-ArchiveEntries([string]$ArchiveDirectory) {
    $entries = [System.Collections.Generic.List[object]]::new()
    if (-not (Test-Path -LiteralPath $ArchiveDirectory)) { return $entries }
    foreach ($file in (Get-ChildItem -LiteralPath $ArchiveDirectory -Filter '*.md' -File)) {
        foreach ($entry in (Get-DeferredEntries $file.FullName)) {
            $entries.Add($entry)
        }
    }
    $entries
}

function Get-TaskFieldIds($Entry) {
    $raw = [string]$Entry.Fields['task']
    if (-not $raw) { return @() }
    @($raw -split '[,\s]+' | ForEach-Object { $_.Trim().Trim('`', '.', ';') } | Where-Object { $_ })
}

function Resolve-QueuePath([string]$RepoRoot, [string]$Explicit) {
    if ($Explicit) { return $Explicit }
    $local = Join-Path $RepoRoot '.local\queue\tasks.json'
    if (Test-Path -LiteralPath $local) { return $local }
    try {
        $common = & git -C $RepoRoot rev-parse --git-common-dir 2>$null
        if ($LASTEXITCODE -eq 0 -and $common) {
            $commonPath = [string]$common
            if (-not [System.IO.Path]::IsPathRooted($commonPath)) {
                $commonPath = Join-Path $RepoRoot $commonPath
            }
            $primary = Split-Path -Parent ([System.IO.Path]::GetFullPath($commonPath))
            $candidate = Join-Path $primary '.local\queue\tasks.json'
            if (Test-Path -LiteralPath $candidate) { return $candidate }
        }
    } catch { }
    $null
}

function Get-VerdictRows([string]$Text) {
    $rows = [System.Collections.Generic.List[object]]::new()
    $malformed = [System.Collections.Generic.List[string]]::new()
    if (-not $Text) { return [pscustomobject]@{ Rows = $rows; Malformed = $malformed; HasTable = $false } }
    $inSection = $false
    $hasTable = $false
    $sawHeader = $false
    foreach ($line in ($Text -split "`r?`n")) {
        if ($line -match '^##\s+(.*)$') {
            $inSection = ($Matches[1].Trim() -eq 'Current verdicts')
            continue
        }
        if (-not $inSection) { continue }
        $trimmed = $line.Trim()
        if (-not $trimmed.StartsWith('|')) { continue }
        $cells = @($trimmed.Trim('|') -split '\|' | ForEach-Object { $_.Trim() })
        if (-not $sawHeader) {
            $sawHeader = $true
            $hasTable = $true
            continue
        }
        if ($cells.Count -ge 1 -and $cells[0] -match '^:?-{2,}:?$') { continue }
        if ($cells.Count -ne 9) {
            $malformed.Add("row has $($cells.Count) cells (expected 9): $trimmed")
            continue
        }
        $rows.Add([pscustomobject]@{
                Id             = $cells[0]
                Kind           = $cells[1]
                Status         = $cells[2]
                Priority       = $cells[3]
                Effort         = $cells[4]
                Rationale      = $cells[5]
                Evidence       = $cells[6]
                ActionTrigger  = $cells[7]
                Task           = $cells[8]
                Line           = $trimmed
            })
    }
    [pscustomobject]@{ Rows = $rows; Malformed = $malformed; HasTable = $hasTable }
}

function Get-VerdictIds([string]$Text) {
    $ids = [System.Collections.Generic.List[string]]::new()
    $parsed = Get-VerdictRows $Text
    foreach ($row in $parsed.Rows) {
        if ($row.Id) { $ids.Add($row.Id) }
    }
    $ids
}

function Invoke-BacklogAuditCheck {
    param(
        [string]$RepoRoot,
        [string]$DeliverablePath,
        [string]$QueuePath,
        [string]$BaselineText,
        [bool]$RequireAllOpen,
        [bool]$SkipQueue
    )
    $errors = [System.Collections.Generic.List[string]]::new()
    $warnings = [System.Collections.Generic.List[string]]::new()
    $openPath = Join-Path $RepoRoot 'docs\deferred\open.md'
    $archiveDir = Join-Path $RepoRoot 'docs\deferred\archive'

    if (-not (Test-Path -LiteralPath $DeliverablePath)) {
        $errors.Add("deliverable not found: $DeliverablePath")
        return [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
    }
    $text = Get-Content -Raw -LiteralPath $DeliverablePath
    $parsed = Get-VerdictRows $text
    foreach ($bad in $parsed.Malformed) { $errors.Add("deliverable: $bad") }

    $open = @(Get-DeferredEntries $openPath)
    $openById = @{}
    foreach ($entry in $open) { $openById[$entry.Id] = $entry }
    $archiveEntries = @(Get-ArchiveEntries $archiveDir)
    $archiveById = @{}
    foreach ($entry in $archiveEntries) {
        if (-not $archiveById.ContainsKey($entry.Id)) { $archiveById[$entry.Id] = $entry }
    }

    $tasks = @()
    $taskById = @{}
    $queueAvailable = $false
    if (-not $SkipQueue) {
        $resolvedQueue = Resolve-QueuePath $RepoRoot $QueuePath
        if ($resolvedQueue -and (Test-Path -LiteralPath $resolvedQueue)) {
            try {
                $queue = Get-Content -LiteralPath $resolvedQueue -Raw | ConvertFrom-Json
                $tasks = @($queue.tasks)
                $queueAvailable = $true
            } catch {
                $errors.Add("queue: could not read '$resolvedQueue': $($_.Exception.Message)")
            }
        }
    }
    foreach ($task in $tasks) {
        if ($null -ne $task -and $task.PSObject.Properties['id'] -and $task.id) {
            $taskById[[string]$task.id] = $task
        }
    }

    $seen = @{}
    $defRows = @{}
    foreach ($row in $parsed.Rows) {
        $id = $row.Id
        if (-not $id) {
            $errors.Add("deliverable: row with an empty ID")
            continue
        }
        if ($seen.ContainsKey($id)) {
            $errors.Add("deliverable: duplicate id '$id'")
        }
        $seen[$id] = $true

        $isDef = $id -match "^$($script:DefIdPattern)$"
        $isG = $id -match '^G\d+$'
        if ($row.Kind -eq 'DEF' -and -not $isDef) {
            $errors.Add("$id`: Kind is DEF but the id is not a DEF id")
        } elseif ($row.Kind -eq 'G' -and -not $isG) {
            $errors.Add("$id`: Kind is G but the id is not G<number>")
        } elseif ($row.Kind -notin @('DEF', 'G')) {
            $errors.Add("$id`: Kind must be DEF or G (got '$($row.Kind)')")
        }
        if ($isDef) { $defRows[$id] = $row }

        $status = $row.Status.ToLowerInvariant()
        if ($status -notin $script:VerdictStatuses) {
            $errors.Add("$id`: invalid status '$($row.Status)'")
        }
        if (Test-EmptyCell $row.Evidence) {
            $errors.Add("$id`: evidence is required")
        }
        if ($status -ne 'closed') {
            if ($row.Priority.ToLowerInvariant() -notin $script:Priorities) {
                $errors.Add("$id`: Priority must be high, medium, or low (got '$($row.Priority)')")
            }
            if ($row.Effort -cnotin $script:Efforts) {
                $errors.Add("$id`: Effort must be S, M, or L (got '$($row.Effort)')")
            }
            if (Test-EmptyCell $row.Rationale) {
                $errors.Add("$id`: a one-line Priority/Effort rationale is required")
            }
        }
        if ($status -in $script:ActionStatuses -and (Test-EmptyCell $row.ActionTrigger)) {
            $errors.Add("$id`: status '$status' requires a non-empty Action / Trigger")
        }
        if ($status -eq 'actionable') {
            if (Test-EmptyCell $row.Task) {
                $errors.Add("$id`: status 'actionable' requires a Task id")
            } elseif ($queueAvailable -and -not $taskById.ContainsKey($row.Task)) {
                $errors.Add("$id`: Task '$($row.Task)' is not in the queue")
            }
        }

        if ($isDef) {
            $openEntry = $openById[$id]
            $archiveEntry = $archiveById[$id]
            if ($status -eq 'closed') {
                if ($null -ne $openEntry) {
                    $errors.Add("$id`: status is closed but the item is still in docs/deferred/open.md")
                }
                if ($null -eq $archiveEntry) {
                    $errors.Add("$id`: status is closed but there is no archive entry")
                } else {
                    if (-not ([string]$archiveEntry.State).ToLowerInvariant().StartsWith('resolved')) {
                        $errors.Add("$id`: status is closed but the archive state is '$($archiveEntry.State)'")
                    }
                    $bodyText = ($archiveEntry.Body -join "`n")
                    if ($bodyText -notmatch '(?m)^- Resolved \(') {
                        $errors.Add("$id`: status is closed but the archive entry has no '- Resolved (' bullet")
                    }
                }
            } else {
                if ($null -eq $openEntry) {
                    $errors.Add("$id`: status is '$status' but the item is not in docs/deferred/open.md")
                } elseif ($status -eq 'actionable' -and -not (Test-EmptyCell $row.Task)) {
                    $fieldIds = @(Get-TaskFieldIds $openEntry)
                    if ($fieldIds -notcontains $row.Task) {
                        $errors.Add("$id`: Task '$($row.Task)' does not match the open.md - Task field ($($fieldIds -join ', '))")
                    }
                }
            }
        }
    }

    if ($RequireAllOpen) {
        foreach ($entry in $open) {
            if (-not $defRows.ContainsKey($entry.Id)) {
                $errors.Add("$($entry.Id): open item has no verdict row in the deliverable")
            }
        }
    }

    if ($BaselineText) {
        $baselineIds = @(Get-VerdictIds $BaselineText)
        foreach ($priorId in $baselineIds) {
            if (-not $seen.ContainsKey($priorId)) {
                $errors.Add("deliverable: missing prior id '$priorId'")
            }
        }
    }

    [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
}

function Assert-BacklogAuditTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: ${Detail}" }
}

function Invoke-BacklogAuditSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-check-backlog-audit-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    try {
        $repo = Join-Path $testDir 'repo'
        $queueDir = Join-Path $repo '.local\queue'
        $docsDir = Join-Path $repo 'docs'
        New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $docsDir 'deferred\archive') -Force | Out-Null
        $openPath = Join-Path $docsDir 'deferred\open.md'
        $archivePath = Join-Path $docsDir 'deferred\archive\2026-12.md'
        $queuePath = Join-Path $queueDir 'tasks.json'
        $deliverablePath = Join-Path $docsDir 'deferred\backlog-audit.md'

        function Set-Fixture {
            param([string]$Open, [string]$Archive, [string]$Tasks, [string]$Deliverable)
            [System.IO.File]::WriteAllText($openPath, $Open, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($archivePath, $Archive, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($queuePath, $Tasks, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($deliverablePath, $Deliverable, [System.Text.UTF8Encoding]::new($false))
        }

        $header = @"
# Backlog audit

## Current verdicts

| ID | Kind | Status | Priority | Effort | Rationale | Evidence | Action / Trigger | Task |
|---|---|---|---|---|---|---|---|---|
"@ + "`n"
        $cleanOpen = @"
# Deferred

### DEF-2026-12-01-alpha-issue — Alpha — open
- Function: SQLAlpha
- Task: open-task
"@
        $cleanArchive = "### DEF-2026-12-01-alpha-issue — Alpha — open`n"
        $cleanTasks = '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'
        $cleanRow = '| DEF-2026-12-01-alpha-issue | DEF | open | medium | M | still relevant | `sdk/src/a.rs:1` | — | — |'
        $cleanDeliverable = $header + $cleanRow + "`n"

        Set-Fixture $cleanOpen $cleanArchive $cleanTasks $cleanDeliverable
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $true -SkipQueue $false
        Assert-BacklogAuditTrue ($result.Errors.Count -eq 0) 'clean' ("expected no errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS clean'

        # --- seeded-empty-allowed-without-require-all-open ------------------
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks "# Backlog audit`n`nFirst audit pending.`n"
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue ($result.Errors.Count -eq 0) 'seeded-empty' ("expected no errors, got: " + ($result.Errors -join '; '))
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $true -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'no verdict row' }).Count -eq 1) 'require-all-open' 'RequireAllOpen flags an open item without a row'
        Write-Host 'PASS seeded-empty'

        # --- prior-id-preserved ---------------------------------------------
        $prior = $header + $cleanRow + "`n| G1 | G | open | low | S | note | `docs/a.md:1` | — | — |`n"
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks $cleanDeliverable
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText $prior -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match "missing prior id 'G1'" }).Count -eq 1) 'prior-id' 'a dropped prior G id is an error'
        Write-Host 'PASS prior-id'

        # --- duplicate-id ---------------------------------------------------
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $cleanRow + "`n" + $cleanRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match "duplicate id" }).Count -eq 1) 'duplicate-id' 'a duplicate row is an error'
        Write-Host 'PASS duplicate-id'

        # --- priority-effort-required ---------------------------------------
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | open | — | — | — | `sdk/src/a.rs:1` | — | — |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'Priority must be' }).Count -eq 1) 'priority-required' 'an open row needs a valid Priority'
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'Effort must be' }).Count -eq 1) 'effort-required' 'an open row needs a valid Effort'
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'rationale is required' }).Count -eq 1) 'rationale-required' 'an open row needs a rationale'
        Write-Host 'PASS priority-effort-required'

        # --- evidence-required ----------------------------------------------
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | open | medium | M | why | — | — | — |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'evidence is required' }).Count -eq 1) 'evidence-required' 'every row needs evidence'
        Write-Host 'PASS evidence-required'

        # --- action-trigger-required ----------------------------------------
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | conditional | medium | M | why | `sdk/src/a.rs:1` | — | — |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'requires a non-empty Action / Trigger' }).Count -eq 1) 'action-trigger' 'a conditional row needs an Action / Trigger'
        Write-Host 'PASS action-trigger-required'

        # --- actionable-task-must-exist-and-match ---------------------------
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | actionable | high | S | why | `sdk/src/a.rs:1` | do it | ghost-task |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match "Task 'ghost-task' is not in the queue" }).Count -eq 1) 'actionable-missing-task' 'an actionable row needs a real task'
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | actionable | high | S | why | `sdk/src/a.rs:1` | do it | other-task |'
        Set-Fixture $cleanOpen $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"other-task","title":"Other","status":"pending","goal":"work"}]}' ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'does not match the open.md - Task field' }).Count -eq 1) 'actionable-task-match' 'an actionable row task must match the open.md - Task field'
        Write-Host 'PASS actionable-task'

        # --- closed-row-checks ----------------------------------------------
        $closedRow = '| DEF-2026-12-01-alpha-issue | DEF | closed | — | — | resolved | `docs/deferred/archive/2026-12.md` | — | — |'
        Set-Fixture '' "### DEF-2026-12-01-alpha-issue — Alpha — resolved (2026-12-02)`n- Resolved (2026-12-02, task): done`n" $cleanTasks ($header + $closedRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue ($result.Errors.Count -eq 0) 'closed-clean' ("expected no errors, got: " + ($result.Errors -join '; '))
        Set-Fixture $cleanOpen "### DEF-2026-12-01-alpha-issue — Alpha — resolved (2026-12-02)`n- Resolved (2026-12-02, task): done`n" $cleanTasks ($header + $closedRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'still in docs/deferred/open.md' }).Count -eq 1) 'closed-in-open' 'a closed row still in open.md is an error'
        Set-Fixture '' "### DEF-2026-12-01-alpha-issue — Alpha — resolved (2026-12-02)`n" $cleanTasks ($header + $closedRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match "no '- Resolved \(' bullet" }).Count -eq 1) 'closed-no-bullet' 'a closed row needs a Resolved bullet'
        Write-Host 'PASS closed-row'

        # --- non-closed-row-must-be-open ------------------------------------
        Set-Fixture '' $cleanArchive $cleanTasks ($header + $cleanRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $false
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'not in docs/deferred/open.md' }).Count -eq 1) 'open-row-missing' 'a non-closed row must be in open.md'
        Write-Host 'PASS non-closed-row'

        # --- g-row ----------------------------------------------------------
        $gRow = '| G1 | G | actionable | medium | S | cleanup | `scripts/a.ps1:1` | do it | open-task |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $cleanRow + "`n" + $gRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $true -SkipQueue $false
        Assert-BacklogAuditTrue ($result.Errors.Count -eq 0) 'g-row' ("expected no errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS g-row'

        # --- skip-queue -----------------------------------------------------
        $badRow = '| DEF-2026-12-01-alpha-issue | DEF | actionable | high | S | why | `sdk/src/a.rs:1` | do it | ghost-task |'
        Set-Fixture $cleanOpen $cleanArchive $cleanTasks ($header + $badRow + "`n")
        $result = Invoke-BacklogAuditCheck -RepoRoot $repo -DeliverablePath $deliverablePath -QueuePath $queuePath -BaselineText '' -RequireAllOpen $false -SkipQueue $true
        Assert-BacklogAuditTrue (@($result.Errors | Where-Object { $_ -match 'is not in the queue' }).Count -eq 0) 'skip-queue' 'SkipQueue skips the queue existence check'
        Write-Host 'PASS skip-queue'
    } finally {
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all check-backlog-audit self-tests passed'
}

if ($SelfTest) {
    try {
        Invoke-BacklogAuditSelfTests
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

$repoRoot = (Resolve-Path -LiteralPath $Root).Path
$deliverableFull = if ([System.IO.Path]::IsPathRooted($Deliverable)) {
    $Deliverable
} else {
    Join-Path $repoRoot $Deliverable
}
$baselineText = ''
if ($BaselinePath) {
    if (-not (Test-Path -LiteralPath $BaselinePath)) {
        throw "baseline file not found: $BaselinePath"
    }
    $baselineText = Get-Content -Raw -LiteralPath $BaselinePath
} else {
    $relative = [System.IO.Path]::GetRelativePath($repoRoot, [System.IO.Path]::GetFullPath($deliverableFull)).Replace('\', '/')
    $baselineLines = & git -C $repoRoot show ("{0}:{1}" -f $BaselineRef, $relative) 2>$null
    if ($LASTEXITCODE -eq 0) {
        $baselineText = ($baselineLines -join "`n")
    }
}
$result = Invoke-BacklogAuditCheck -RepoRoot $repoRoot -DeliverablePath $deliverableFull -QueuePath $QueuePath -BaselineText $baselineText -RequireAllOpen ([bool]$RequireAllOpen) -SkipQueue ([bool]$SkipQueue)
foreach ($warning in $result.Warnings) { Write-Host "WARN: $warning" }
foreach ($errorItem in $result.Errors) { Write-Host "ERROR: $errorItem" }
if ($result.Errors.Count -gt 0) {
    Write-Host ("check-backlog-audit: {0} error(s), {1} warning(s)" -f $result.Errors.Count, $result.Warnings.Count)
    exit 1
}
Write-Host ("check-backlog-audit: ok ({0} warning(s))" -f $result.Warnings.Count)
exit 0
