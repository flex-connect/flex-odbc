<#
.SYNOPSIS
Check that the deferred log, its index, and the local queue agree.

.DESCRIPTION
Runs in the gate and in CI. The docs checks need only the repository:

  * every open DEF entry in `docs/deferred/open.md` must not already be
    `resolved` in `docs/deferred/archive/*.md`;
  * `docs/deferred.md` must report the same open-item count as `open.md`;
  * open DEF ids must be unique and their `- Task:` / `- PR:` fields must be
    well formed;
  * an open DEF whose `- PR:` names a merged pull request (a commit on HEAD
    with `(#<number>)` in its subject) must be closed.

When the local queue is available (`.local/queue/tasks.json` in the checkout
or in the primary checkout of a linked worktree), the queue checks also run:

  * an open DEF whose `- Task:` names a missing task is an error;
  * an open DEF whose `- Task:` names only done task(s) is an error (close it
    in the same PR that completes the task);
  * an open DEF whose id is named in a done task's goal, notes, or title is a
    warning when no open `- Task:` link covers it (partial or follow-up work
    can legitimately leave the DEF open);
  * an open task that names a DEF already resolved in the archive is a warning.

Use `-SkipQueue` to run only the docs checks (CI has no local queue).

.EXAMPLE
.\scripts\check-backlog.ps1
.\scripts\check-backlog.ps1 -SkipQueue
.\scripts\check-backlog.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$Root = (Split-Path -Parent $PSScriptRoot),
    [string]$QueuePath = '',
    [switch]$SkipQueue,
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

$script:DefIdPattern = 'DEF-\d{4}-\d{2}-\d{2}-[a-z0-9]+(?:-[a-z0-9]+)*'
$script:TaskIdPattern = '^[a-z0-9][a-z0-9-]*$'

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
                Line   = $line
            }
            $entries.Add($current)
        } elseif ($null -ne $current -and $line -match '^- ([A-Za-z ]+):\s*(.*)$') {
            $current.Fields[$Matches[1].Trim().ToLowerInvariant()] = $Matches[2].Trim()
        }
    }
    $entries
}

function Get-ArchiveStates([string]$ArchiveDirectory) {
    $states = @{}
    if (-not (Test-Path -LiteralPath $ArchiveDirectory)) { return $states }
    foreach ($file in (Get-ChildItem -LiteralPath $ArchiveDirectory -Filter '*.md' -File)) {
        foreach ($entry in (Get-DeferredEntries $file.FullName)) {
            $states[$entry.Id] = $entry.State
        }
    }
    $states
}

function Get-DeferredIndexCount([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    $text = Get-Content -LiteralPath $Path -Raw
    if ($text -match 'Open items:\s*(\d+)\s+in\s+`docs/deferred/open\.md`') {
        return [int]$Matches[1]
    }
    $null
}

function Get-TaskFieldIds($Entry) {
    $raw = [string]$Entry.Fields['task']
    if (-not $raw) { return @() }
    @($raw -split '[,\s]+' | ForEach-Object { $_.Trim().Trim('`', '.', ';') } | Where-Object { $_ })
}

function Get-PrFieldNumbers($Entry) {
    $raw = [string]$Entry.Fields['pr']
    if (-not $raw) { return @() }
    @([regex]::Matches($raw, '#?(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
}

function Test-PrMerged([string]$RepoRoot, [int]$Number) {
    if (-not (Test-Path -LiteralPath $RepoRoot)) { return $false }
    $ref = 'HEAD'
    foreach ($candidate in @('main', 'origin/main')) {
        try {
            & git -C $RepoRoot rev-parse --verify --quiet $candidate 2>$null | Out-Null
            if ($LASTEXITCODE -eq 0) { $ref = $candidate; break }
        } catch { }
    }
    try {
        $subjects = & git -C $RepoRoot log --format=%s -n 5000 $ref 2>$null
        if ($LASTEXITCODE -ne 0) { return $false }
    } catch {
        return $false
    }
    $pattern = '\(#' + $Number + '\)'
    foreach ($subject in @($subjects)) {
        if ([string]$subject -match $pattern) { return $true }
    }
    $false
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

function Get-TaskCloses($Task) {
    if ($null -eq $Task -or -not $Task.PSObject.Properties['closes'] -or $null -eq $Task.closes) { return @() }
    @($Task.closes | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function Get-TaskText($Task) {
    $parts = @()
    foreach ($name in @('goal', 'notes', 'title')) {
        if ($Task.PSObject.Properties[$name] -and $null -ne $Task.$name) {
            $parts += [string]$Task.$name
        }
    }
    $parts += @(Get-TaskCloses $Task)
    $parts -join ' '
}

function Invoke-BacklogCheck {
    param(
        [string]$RepoRoot,
        [string]$QueuePath,
        [bool]$SkipQueue
    )
    $errors = [System.Collections.Generic.List[string]]::new()
    $warnings = [System.Collections.Generic.List[string]]::new()
    $openPath = Join-Path $RepoRoot 'docs\deferred\open.md'
    $indexPath = Join-Path $RepoRoot 'docs\deferred.md'
    $archiveDir = Join-Path $RepoRoot 'docs\deferred\archive'

    if (-not (Test-Path -LiteralPath $openPath)) {
        $errors.Add("docs/deferred/open.md not found under $RepoRoot")
        return [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
    }

    $open = @(Get-DeferredEntries $openPath)
    $archive = Get-ArchiveStates $archiveDir
    $seen = @{}
    foreach ($entry in $open) {
        if ($entry.Id -notmatch "^$($script:DefIdPattern)$") {
            $errors.Add("open.md: malformed DEF heading '$($entry.Id)'")
            continue
        }
        if ($seen.ContainsKey($entry.Id)) {
            $errors.Add("open.md: duplicate DEF id '$($entry.Id)'")
        }
        $seen[$entry.Id] = $true
        if ($archive.ContainsKey($entry.Id) -and ([string]$archive[$entry.Id]).ToLowerInvariant().StartsWith('resolved')) {
            $errors.Add("$($entry.Id): archive says '$($archive[$entry.Id])' but the item is still in open.md")
        }
        foreach ($taskId in (Get-TaskFieldIds $entry)) {
            if ($taskId -notmatch $script:TaskIdPattern) {
                $errors.Add("$($entry.Id): - Task field '$taskId' is not a task id")
            }
        }
        foreach ($number in (Get-PrFieldNumbers $entry)) {
            if (Test-PrMerged $RepoRoot $number) {
                $errors.Add("$($entry.Id): - PR field names merged PR #$number; close the item")
            }
        }
    }

    $expected = Get-DeferredIndexCount $indexPath
    if ($null -eq $expected) {
        $errors.Add('docs/deferred.md: missing "Open items: <n> in `docs/deferred/open.md`" line')
    } elseif ($expected -ne $open.Count) {
        $errors.Add("docs/deferred.md says $expected open items; open.md has $($open.Count)")
    }

    if (-not $SkipQueue) {
        $resolvedQueue = Resolve-QueuePath $RepoRoot $QueuePath
        if ($resolvedQueue -and (Test-Path -LiteralPath $resolvedQueue)) {
            try {
                $queue = Get-Content -LiteralPath $resolvedQueue -Raw | ConvertFrom-Json
                $tasks = @($queue.tasks)
            } catch {
                $errors.Add("queue: could not read '$resolvedQueue': $($_.Exception.Message)")
                $tasks = @()
            }
            $taskById = @{}
            foreach ($task in $tasks) {
                if ($null -ne $task -and $task.PSObject.Properties['id'] -and $task.id) {
                    $taskById[[string]$task.id] = $task
                }
            }
            $openIds = @{}
            foreach ($entry in $open) { $openIds[$entry.Id] = $true }
            $openLinkedDefs = @{}
            # A grouped task lists the deferred entries it must close in its
            # optional `closes` array. A done task whose listed entry is still
            # open is an error; an explicit exclusion removes the id from
            # closes first (queue-control -ExcludeSubItem).
            $doneClosedOpen = @{}
            foreach ($task in $tasks) {
                if ($null -eq $task -or -not $task.PSObject.Properties['id'] -or -not $task.id) { continue }
                $taskId = [string]$task.id
                $closes = @(Get-TaskCloses $task)
                if ($closes.Count -eq 0) { continue }
                $status = [string]$task.status
                foreach ($defId in $closes) {
                    if ($status -eq 'done' -and $openIds.ContainsKey($defId)) {
                        $doneClosedOpen["$defId|$taskId"] = $true
                        $errors.Add("$defId`: done task '$taskId' lists it in closes but it is still open in docs/deferred/open.md; close the entry or remove it from closes before closing the task")
                    } elseif ($status -ne 'done' -and $openIds.ContainsKey($defId)) {
                        $openLinkedDefs[$defId] = $true
                    }
                }
            }

            foreach ($entry in $open) {
                $openLinks = @()
                $doneLinks = @()
                foreach ($taskId in (Get-TaskFieldIds $entry)) {
                    if (-not $taskById.ContainsKey($taskId)) {
                        $errors.Add("$($entry.Id): - Task '$taskId' is not in the queue")
                        continue
                    }
                    $status = [string]$taskById[$taskId].status
                    if ($status -eq 'done') { $doneLinks += $taskId }
                    else { $openLinks += $taskId }
                }
                if ($openLinks.Count -gt 0) {
                    $openLinkedDefs[$entry.Id] = $true
                    if ($doneLinks.Count -gt 0) {
                        $warnings.Add("$($entry.Id): - Task also names done task(s) $($doneLinks -join ', ')")
                    }
                } elseif ($doneLinks.Count -gt 0) {
                    $errors.Add("$($entry.Id): - Task '$($doneLinks -join ', ')' is done; close the DEF entry")
                }
            }

            $seenWarnings = @{}
            foreach ($task in $tasks) {
                if ($null -eq $task -or -not $task.PSObject.Properties['id'] -or -not $task.id) { continue }
                $text = Get-TaskText $task
                $status = [string]$task.status
                foreach ($match in [regex]::Matches($text, $script:DefIdPattern)) {
                    $defId = $match.Value
                    $key = "$defId|$($task.id)|$status"
                    if ($seenWarnings.ContainsKey($key)) { continue }
                    if ($status -eq 'done' -and $openIds.ContainsKey($defId) -and -not $openLinkedDefs.ContainsKey($defId) -and -not $doneClosedOpen.ContainsKey("$defId|$($task.id)")) {
                        $seenWarnings[$key] = $true
                        $warnings.Add("$defId`: done task '$($task.id)' mentions an open DEF; close it, link it to an open task with `- Task:`, or record why it is a follow-up")
                    } elseif ($status -ne 'done' -and $archive.ContainsKey($defId) -and ([string]$archive[$defId]).ToLowerInvariant().StartsWith('resolved')) {
                        $seenWarnings[$key] = $true
                        $warnings.Add("$defId`: open task '$($task.id)' references a DEF already resolved in the archive")
                    }
                }
            }
        }
    }

    [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
}

function Assert-BacklogTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: ${Detail}" }
}

function Invoke-BacklogSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-check-backlog-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    try {
        $repo = Join-Path $testDir 'repo'
        $queueDir = Join-Path $repo '.local\queue'
        $docsDir = Join-Path $repo 'docs'
        New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
        New-Item -ItemType Directory -Path (Join-Path $docsDir 'deferred\archive') -Force | Out-Null
        $openPath = Join-Path $docsDir 'deferred\open.md'
        $indexPath = Join-Path $docsDir 'deferred.md'
        $archivePath = Join-Path $docsDir 'deferred\archive\2026-12.md'
        $queuePath = Join-Path $queueDir 'tasks.json'

        function Set-Fixture {
            param([string]$Open, [string]$Index, [string]$Archive, [string]$Tasks)
            [System.IO.File]::WriteAllText($openPath, $Open, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($indexPath, $Index, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($archivePath, $Archive, [System.Text.UTF8Encoding]::new($false))
            [System.IO.File]::WriteAllText($queuePath, $Tasks, [System.Text.UTF8Encoding]::new($false))
        }

        $cleanOpen = @"
# Deferred

### DEF-2026-12-01-alpha-issue — Alpha — open
- Function: SQLAlpha
- Task: open-task
"@
        $cleanIndex = "Open items: 1 in ``docs/deferred/open.md``.`n"
        $cleanArchive = "### DEF-2026-12-01-alpha-issue — Alpha — open`n"
        $cleanTasks = '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive $cleanTasks
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue ($result.Errors.Count -eq 0) 'clean' ("expected no errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS clean'

        # --- count mismatch -------------------------------------------------
        Set-Fixture $cleanOpen "Open items: 2 in ``docs/deferred/open.md``.`n" $cleanArchive $cleanTasks
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match 'says 2 open items' }).Count -eq 1) 'count-mismatch' 'a wrong index count is an error'
        Write-Host 'PASS count-mismatch'

        # --- resolved-in-open ----------------------------------------------
        Set-Fixture $cleanOpen $cleanIndex "### DEF-2026-12-01-alpha-issue — Alpha — resolved (2026-12-02)`n" $cleanTasks
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match 'still in open.md' }).Count -eq 1) 'resolved-in-open' 'a resolved archive entry still in open.md is an error'
        Write-Host 'PASS resolved-in-open'

        # --- done-task-references-open-def ---------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"done-task","title":"Done","status":"done","goal":"Fix DEF-2026-12-01-alpha-issue"}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Warnings | Where-Object { $_ -match "done task 'done-task' mentions an open DEF" }).Count -eq 1) 'done-task-references-open-def' 'a done task naming an open DEF is a warning when no open link covers it'
        Write-Host 'PASS done-task-references-open-def'

        # --- covered-by-open-task -------------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"done-task","title":"Done","status":"done","goal":"Fix DEF-2026-12-01-alpha-issue"}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue ($result.Errors.Count -eq 0 -and @($result.Warnings | Where-Object { $_ -match 'done-task' }).Count -eq 0) 'covered-by-open-task' 'an open - Task link suppresses the done-task warning'
        Write-Host 'PASS covered-by-open-task'

        # --- done-task-closes-open-def --------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"group-task","title":"Group","status":"done","goal":"work","closes":["DEF-2026-12-01-alpha-issue"]}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match "lists it in closes but it is still open" }).Count -eq 1) 'done-task-closes-open-def' 'a done task whose closes entry is still open is an error'
        Assert-BacklogTrue (@($result.Warnings | Where-Object { $_ -match "done task 'group-task' mentions an open DEF" }).Count -eq 0) 'done-task-closes-open-def' 'the closes error replaces the generic warning'
        Write-Host 'PASS done-task-closes-open-def'

        # --- grouped-task-closes-open ---------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"group-task","title":"Group","status":"pending","goal":"work","closes":["DEF-2026-12-01-alpha-issue"]}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue ($result.Errors.Count -eq 0 -and $result.Warnings.Count -eq 0) 'grouped-task-closes-open' 'a pending grouped task listing an open DEF is clean'
        Write-Host 'PASS grouped-task-closes-open'

        # --- grouped-task-closes-done-excluded ------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"group-task","title":"Group","status":"done","goal":"work","closes":[]}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue ($result.Errors.Count -eq 0 -and $result.Warnings.Count -eq 0) 'grouped-task-closes-excluded' 'a done task with the excluded DEF removed from closes is clean'
        Write-Host 'PASS grouped-task-closes-excluded'

        # --- task-field-done ------------------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"done","goal":"work"}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match "Task 'open-task' is done" }).Count -eq 1) 'task-field-done' 'a - Task field naming a done task is an error'
        Write-Host 'PASS task-field-done'

        # --- task-field-missing ---------------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match "Task 'open-task' is not in the queue" }).Count -eq 1) 'task-field-missing' 'a - Task field naming a missing task is an error'
        Write-Host 'PASS task-field-missing'

        # --- skip-queue -----------------------------------------------------
        Set-Fixture $cleanOpen $cleanIndex $cleanArchive '{"version":1,"tasks":[{"id":"done-task","title":"Done","status":"done","goal":"Fix DEF-2026-12-01-alpha-issue"}]}'
        $result = Invoke-BacklogCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true
        Assert-BacklogTrue ($result.Errors.Count -eq 0) 'skip-queue' 'SkipQueue ignores the queue'
        Write-Host 'PASS skip-queue'

        # --- merged-pr ------------------------------------------------------
        $gitRepo = Join-Path $testDir 'gitrepo'
        New-Item -ItemType Directory -Path $gitRepo -Force | Out-Null
        & git -C $gitRepo init -q 2>$null | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $gitRepo 'a.txt'), 'a', [System.Text.UTF8Encoding]::new($false))
        & git -C $gitRepo add a.txt 2>$null | Out-Null
        & git -C $gitRepo -c user.name=test -c user.email=test@example.invalid commit -q -m 'Fix thing (#42)' 2>$null | Out-Null
        Assert-BacklogTrue (Test-PrMerged $gitRepo 42) 'merged-pr' 'a commit subject with (#42) counts as merged'
        Assert-BacklogTrue (-not (Test-PrMerged $gitRepo 43)) 'merged-pr' 'an unreferenced PR number is not merged'
        $prOpen = @"
# Deferred

### DEF-2026-12-01-alpha-issue — Alpha — open
- Function: SQLAlpha
- PR: #42
"@
        New-Item -ItemType Directory -Path (Join-Path $gitRepo 'docs\deferred\archive') -Force | Out-Null
        [System.IO.File]::WriteAllText((Join-Path $gitRepo 'docs\deferred\open.md'), $prOpen, [System.Text.UTF8Encoding]::new($false))
        [System.IO.File]::WriteAllText((Join-Path $gitRepo 'docs\deferred.md'), $cleanIndex, [System.Text.UTF8Encoding]::new($false))
        [System.IO.File]::WriteAllText((Join-Path $gitRepo 'docs\deferred\archive\2026-12.md'), $cleanArchive, [System.Text.UTF8Encoding]::new($false))
        $result = Invoke-BacklogCheck -RepoRoot $gitRepo -QueuePath '' -SkipQueue $true
        Assert-BacklogTrue (@($result.Errors | Where-Object { $_ -match 'merged PR #42' }).Count -eq 1) 'merged-pr' 'an open DEF naming a merged PR is an error'
        Write-Host 'PASS merged-pr'
    } finally {
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all check-backlog self-tests passed'
}

if ($SelfTest) {
    try {
        Invoke-BacklogSelfTests
        exit 0
    } catch {
        Write-Host $_.Exception.Message
        exit 1
    }
}

$repoRoot = (Resolve-Path -LiteralPath $Root).Path
$result = Invoke-BacklogCheck -RepoRoot $repoRoot -QueuePath $QueuePath -SkipQueue ([bool]$SkipQueue)
foreach ($warning in $result.Warnings) { Write-Host "WARN: $warning" }
foreach ($errorItem in $result.Errors) { Write-Host "ERROR: $errorItem" }
if ($result.Errors.Count -gt 0) {
    Write-Host ("check-backlog: {0} error(s), {1} warning(s)" -f $result.Errors.Count, $result.Warnings.Count)
    exit 1
}
Write-Host ("check-backlog: ok ({0} warning(s))" -f $result.Warnings.Count)
exit 0
