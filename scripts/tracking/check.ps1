# Check the canonical tracking item store and its generated views.
# Dot-sourced by `scripts/check-tracking.ps1`; defines functions only.

$script:ItemIdPattern = '^(?:ARC|DOC|CI|CMP|CON|DP|FFI|MEM|PRF|SEC|TST|WIR|WFL)\d{3}-[a-z0-9]+(?:-[a-z0-9]+)*$'
$script:ItemIdRefPattern = '(?:ARC|DOC|CI|CMP|CON|DP|FFI|MEM|PRF|SEC|TST|WIR|WFL)\d{3}-[a-z0-9]+(?:-[a-z0-9]+)*'
$script:TaskIdPattern = '^[A-Za-z0-9][A-Za-z0-9_.-]*$'
$script:TrackPattern = '^(?:architecture|ci|compliance|concurrency|design-patterns|docs|ffi|memory|performance|security|testing|wire|workflow)$'
$script:DatePattern = '^\d{4}-\d{2}-\d{2}$'

function Test-TrackingPrMerged {
    param([string]$RepoRoot, [int]$Number)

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
    return $false
}

function Resolve-TrackingQueuePath {
    param([string]$RepoRoot, [string]$Explicit)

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
    return $null
}

function Get-TrackingTaskCloses {
    param($Task)
    if ($null -eq $Task -or -not $Task.PSObject.Properties['closes'] -or $null -eq $Task.closes) { return @() }
    return @($Task.closes | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function Get-TrackingTaskText {
    param($Task)
    $parts = @()
    foreach ($name in @('goal', 'notes', 'title')) {
        if ($Task.PSObject.Properties[$name] -and $null -ne $Task.$name) {
            $parts += [string]$Task.$name
        }
    }
    $parts += @(Get-TrackingTaskCloses -Task $Task)
    return ($parts -join ' ')
}

function Get-TrackingBaselineIds {
    param([string]$RepoRoot, [string]$Ref)

    $ids = [System.Collections.Generic.HashSet[string]]::new()
    $tree = & git -C $RepoRoot ls-tree -r --name-only $Ref docs/tracking/items 2>$null
    if ($LASTEXITCODE -eq 0 -and $tree) {
        foreach ($path in @($tree)) {
            if ([string]$path -match '\.md$') {
                [void]$ids.Add([System.IO.Path]::GetFileNameWithoutExtension([string]$path))
            }
        }
        return ,$ids
    }
    $archiveFiles = & git -C $RepoRoot ls-tree -r --name-only $Ref docs/deferred/archive 2>$null
    if ($LASTEXITCODE -eq 0) {
        foreach ($path in @($archiveFiles)) {
            if ([string]$path -notmatch '\.md$') { continue }
            $text = ((& git -C $RepoRoot show "${Ref}:$path" 2>$null) -join "`n")
            foreach ($match in [regex]::Matches($text, '(?m)^### (DEF-\S+)')) {
                [void]$ids.Add($match.Groups[1].Value)
            }
        }
    }
    foreach ($legacy in @('docs/deferred/open.md', 'docs/deferred/backlog-audit.md')) {
        $text = ((& git -C $RepoRoot show "${Ref}:$legacy" 2>$null) -join "`n")
        if (-not $text) { continue }
        foreach ($match in [regex]::Matches($text, '(?m)^### (DEF-\S+)')) {
            [void]$ids.Add($match.Groups[1].Value)
        }
        foreach ($match in [regex]::Matches($text, '(?m)^\| (G\d+) \|')) {
            [void]$ids.Add($match.Groups[1].Value)
        }
    }
    return ,$ids
}

function Get-TrackingRenameMap {
    param([string]$RepoRoot)

    $map = @{}
    $path = Join-Path $RepoRoot 'docs/tracking/id-migration-2027-01.md'
    if (-not (Test-Path -LiteralPath $path)) { return $map }
    foreach ($line in (Get-Content -LiteralPath $path)) {
        if ($line -match '^\| `([^`]+)` \| `([^`]+)` \|') {
            $map[$Matches[1]] = $Matches[2]
        }
    }
    return $map
}

function Get-TrackingChangedItemIds {
    param([string]$RepoRoot, [string]$BaselineRef)

    $ids = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::OrdinalIgnoreCase)
    if (-not $BaselineRef) { return ,$ids }
    $paths = @()
    $paths += & git -C $RepoRoot diff --name-only --no-renames $BaselineRef HEAD -- docs/tracking/items 2>$null
    $paths += & git -C $RepoRoot diff --name-only --no-renames -- docs/tracking/items 2>$null
    $paths += & git -C $RepoRoot diff --name-only --no-renames --cached -- docs/tracking/items 2>$null
    $paths += & git -C $RepoRoot ls-files --others --exclude-standard -- docs/tracking/items 2>$null
    foreach ($path in @($paths)) {
        $normalized = ([string]$path).Trim() -replace '\\', '/'
        if ($normalized -match '^docs/tracking/items/.+/([^/]+)\.md$') {
            [void]$ids.Add($Matches[1])
        }
    }
    return ,$ids
}

function Test-TrackingItemInTaskScope {
    param(
        $Item,
        [string]$TaskId,
        $Task,
        $ChangedIds
    )

    if (-not $TaskId) { return $true }
    if ([string]$Item.Id -eq $TaskId) { return $true }
    if ($ChangedIds -and $ChangedIds.Contains([string]$Item.Id)) { return $true }
    if ($Task) {
        foreach ($closeId in @(Get-TrackingTaskCloses -Task $Task)) {
            if ($closeId -eq [string]$Item.Id) { return $true }
        }
    }
    foreach ($linked in @(Get-TrackingTaskIds -Item $Item)) {
        if ($linked -eq $TaskId) { return $true }
    }
    return $false
}

function Invoke-TrackingCheck {
    param(
        [string]$RepoRoot,
        [string]$QueuePath,
        [bool]$SkipQueue,
        [bool]$RequireAllOpen,
        [string]$BaselineRef,
        [string]$TaskId = ''
    )

    $errors = [System.Collections.Generic.List[string]]::new()
    $warnings = [System.Collections.Generic.List[string]]::new()

    $items = @()
    try {
        $items = @(Get-TrackingItems -Root $RepoRoot)
    } catch {
        $errors.Add("tracking: $($_.Exception.Message)")
        return [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
    }
    if ($items.Count -eq 0) {
        $errors.Add("docs/tracking/items: no items found under $RepoRoot")
        return [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
    }

    $seen = @{}
    foreach ($item in $items) {
        $label = if ($item.Id) { $item.Id } else { $item.FileName }
        if ($item.Id -notmatch $script:ItemIdPattern) {
            $errors.Add("${label}: malformed item id")
        }
        if ($item.FileName -ne ($item.Id + '.md')) {
            $errors.Add("${label}: file name '$($item.FileName)' does not match id '$($item.Id)'")
        }
        if ($seen.ContainsKey($item.Id)) {
            $errors.Add("${label}: duplicate item id")
        }
        $seen[$item.Id] = $true
        if ($script:TrackingKinds -notcontains $item.Kind) {
            $errors.Add("${label}: unknown kind '$($item.Kind)'")
        }
        if ($script:TrackingStates -notcontains $item.State) {
            $errors.Add("${label}: unknown state '$($item.State)'")
        }
        if (-not $item.Title) {
            $errors.Add("${label}: missing title")
        }
        if ($item.Date -notmatch $script:DatePattern) {
            $errors.Add("${label}: malformed date '$($item.Date)'")
        } else {
            $expectedBucket = $item.Date.Substring(0, 7)
            if ($item.Bucket -ne $expectedBucket) {
                $errors.Add("${label}: item is in bucket '$($item.Bucket)' but its date is '$($item.Date)' (expected docs/tracking/items/$expectedBucket/)")
            }
        }

        if ($item.Track -notmatch $script:TrackPattern) {
            $errors.Add("${label}: malformed track '$($item.Track)'")
        }
        if ($item.Priority -and $script:TrackingPriorities -notcontains $item.Priority) {
            $errors.Add("${label}: unknown priority '$($item.Priority)'")
        }
        if ($item.Effort -and $script:TrackingEfforts -notcontains $item.Effort) {
            $errors.Add("${label}: unknown effort '$($item.Effort)'")
        }
        if ($item.StatusText) {
            $status = $item.StatusText.ToLowerInvariant()
            if ($script:TrackingTerminalStates -contains $item.State) {
                if ($status -notmatch '^(resolved|implemented|superseded|retired)\b') {
                    $errors.Add("${label}: state '$($item.State)' disagrees with status_text '$($item.StatusText)'")
                }
            } elseif ($item.State -eq 'accepted') {
                if ($status -notmatch '^accepted\b') {
                    $errors.Add("${label}: state 'accepted' disagrees with status_text '$($item.StatusText)'")
                }
            } elseif ($status -notmatch '^open\b') {
                $errors.Add("${label}: state '$($item.State)' disagrees with status_text '$($item.StatusText)'")
            }
        }
        if ($script:TrackingTerminalStates -notcontains $item.State) {
            $missing = @()
            foreach ($field in @('Priority', 'Effort', 'Rationale', 'Evidence', 'Action')) {
                if (-not $item.$field) { $missing += $field.ToLowerInvariant() }
            }
            if ($missing.Count -gt 0) {
                $errors.Add("${label}: non-terminal item is missing verdict field(s): $($missing -join ', ')")
            }
        }
    }

    foreach ($problem in @(Test-TrackingViews -Root $RepoRoot -Items $items)) {
        $errors.Add($problem)
    }

    $openItems = @($items | Where-Object { $script:TrackingTerminalStates -notcontains $_.State })
    $openIds = @{}
    foreach ($item in $openItems) { $openIds[$item.Id] = $true }
    $terminalIds = @{}
    foreach ($item in $items) {
        if ($script:TrackingTerminalStates -contains $item.State) { $terminalIds[$item.Id] = $true }
    }

    $scopeTask = $null
    $changedIds = $null
    if ($TaskId) {
        $changedIds = Get-TrackingChangedItemIds -RepoRoot $RepoRoot -BaselineRef $BaselineRef
    }

    foreach ($item in $openItems) {
        foreach ($linkedId in @(Get-TrackingTaskIds -Item $item)) {
            if ($linkedId -notmatch $script:TaskIdPattern) {
                $errors.Add("$($item.Id): - Task field '$linkedId' is not a task id")
            }
        }
    }

    if (-not $SkipQueue) {
        $resolvedQueue = Resolve-TrackingQueuePath -RepoRoot $RepoRoot -Explicit $QueuePath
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
            if ($TaskId -and $taskById.ContainsKey($TaskId)) {
                $scopeTask = $taskById[$TaskId]
            }
            $openLinkedDefs = @{}
            $doneClosedOpen = @{}
            foreach ($task in $tasks) {
                if ($null -eq $task -or -not $task.PSObject.Properties['id'] -or -not $task.id) { continue }
                $queueTaskId = [string]$task.id
                $inScope = -not $TaskId -or $queueTaskId -eq $TaskId
                $closes = @(Get-TrackingTaskCloses -Task $task)
                if ($closes.Count -eq 0) { continue }
                $status = [string]$task.status
                foreach ($closeId in $closes) {
                    if (-not $seen.ContainsKey($closeId)) {
                        if ($inScope) {
                            $errors.Add("$queueTaskId`: closes entry '$closeId' is not a tracking item id")
                        }
                        continue
                    }
                    if ($status -eq 'done' -and $openIds.ContainsKey($closeId)) {
                        if ($inScope) {
                            $doneClosedOpen["$closeId|$queueTaskId"] = $true
                            $errors.Add("$closeId`: done task '$queueTaskId' lists it in closes but the item is still non-terminal; close the item or remove it from closes before closing the task")
                        }
                    } elseif ($status -ne 'done' -and $openIds.ContainsKey($closeId)) {
                        $openLinkedDefs[$closeId] = $true
                    }
                }
            }
            foreach ($item in $openItems) {
                $inScope = -not $TaskId -or (Test-TrackingItemInTaskScope -Item $item -TaskId $TaskId -Task $scopeTask -ChangedIds $changedIds)
                $openLinks = @()
                $doneLinks = @()
                $linkedIds = @(Get-TrackingTaskIds -Item $item)
                if ($taskById.ContainsKey($item.Id) -and $linkedIds -notcontains $item.Id) { $linkedIds += $item.Id }
                foreach ($linkedId in $linkedIds) {
                    if (-not $taskById.ContainsKey($linkedId)) {
                        if ($inScope) {
                            $errors.Add("$($item.Id): - Task '$linkedId' is not in the queue")
                        }
                        continue
                    }
                    $status = [string]$taskById[$linkedId].status
                    if ($status -eq 'done') { $doneLinks += $linkedId }
                    else { $openLinks += $linkedId }
                }
                if ($openLinks.Count -gt 0) {
                    $openLinkedDefs[$item.Id] = $true
                    if ($inScope -and $doneLinks.Count -gt 0) {
                        $warnings.Add("$($item.Id): - Task also names done task(s) $($doneLinks -join ', ')")
                    }
                } elseif ($inScope -and $doneLinks.Count -gt 0) {
                    $errors.Add("$($item.Id): - Task '$($doneLinks -join ', ')' is done; close the item")
                }
            }
            $seenWarnings = @{}
            foreach ($task in $tasks) {
                if ($null -eq $task -or -not $task.PSObject.Properties['id'] -or -not $task.id) { continue }
                if ($TaskId -and [string]$task.id -ne $TaskId) { continue }
                $text = Get-TrackingTaskText -Task $task
                $status = [string]$task.status
                foreach ($match in [regex]::Matches($text, $script:ItemIdRefPattern)) {
                    $refId = $match.Value
                    $key = "$refId|$($task.id)|$status"
                    if ($seenWarnings.ContainsKey($key)) { continue }
                    if ($status -eq 'done' -and $openIds.ContainsKey($refId) -and -not $openLinkedDefs.ContainsKey($refId) -and -not $doneClosedOpen.ContainsKey("$refId|$($task.id)")) {
                        $seenWarnings[$key] = $true
                        $warnings.Add("$refId`: done task '$($task.id)' mentions a non-terminal item; close it, link it to an open task with `- Task:`, or record why it is a follow-up")
                    } elseif ($status -ne 'done' -and $terminalIds.ContainsKey($refId)) {
                        $seenWarnings[$key] = $true
                        $warnings.Add("$refId`: open task '$($task.id)' references a terminal item")
                    }
                }
            }
        }
    }

    foreach ($item in $openItems) {
        if ($TaskId -and -not (Test-TrackingItemInTaskScope -Item $item -TaskId $TaskId -Task $scopeTask -ChangedIds $changedIds)) {
            continue
        }
        foreach ($number in @(Get-TrackingPrNumbers -Item $item)) {
            if (Test-TrackingPrMerged -RepoRoot $RepoRoot -Number $number) {
                $errors.Add("$($item.Id): - PR field names merged PR #$number; close the item")
            }
        }
    }

    if ($BaselineRef) {
        $verify = & git -C $RepoRoot rev-parse --verify --quiet $BaselineRef 2>$null
        if ($LASTEXITCODE -ne 0 -or -not $verify) {
            $errors.Add("baseline: cannot resolve ref '$BaselineRef'")
        } else {
            $baselineIds = Get-TrackingBaselineIds -RepoRoot $RepoRoot -Ref $BaselineRef
            $renameMap = Get-TrackingRenameMap -RepoRoot $RepoRoot
            foreach ($id in ($baselineIds | Sort-Object)) {
                $current = $id
                if (-not $seen.ContainsKey($current) -and $renameMap.ContainsKey($id)) { $current = $renameMap[$id] }
                if (-not $seen.ContainsKey($current)) {
                    $errors.Add("baseline item '$id' is missing from docs/tracking/items/")
                }
            }
        }
    }

    return [pscustomobject]@{ Errors = $errors; Warnings = $warnings }
}

function Assert-TrackingTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: ${Detail}" }
}

function Invoke-TrackingSelfTests {
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-check-tracking-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    try {
        $repo = Join-Path $testDir 'repo'
        $itemsDir = Join-Path $repo 'docs\tracking\items'
        $queueDir = Join-Path $repo '.local\queue'
        New-Item -ItemType Directory -Path $itemsDir -Force | Out-Null
        New-Item -ItemType Directory -Path $queueDir -Force | Out-Null
        $queuePath = Join-Path $queueDir 'tasks.json'

        function Get-ItemPath {
            param([string]$Name)
            $month = '2026-12'
            return (Join-Path (Join-Path $itemsDir $month) $Name)
        }
        function Set-ItemFile {
            param([string]$Name, [string]$Content, [string]$Bucket = '')
            $path = Get-ItemPath -Name $Name
            if ($Bucket) { $path = Join-Path (Join-Path $itemsDir $Bucket) $Name }
            $dir = Split-Path -Parent $path
            if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
            [System.IO.File]::WriteAllText($path, $Content, [System.Text.UTF8Encoding]::new($false))
        }
        function Update-Views {
            $items = @(Get-TrackingItems -Root $repo)
            Write-TrackingViews -Root $repo -Items $items | Out-Null
        }
        function Set-Queue {
            param([string]$Json)
            [System.IO.File]::WriteAllText($queuePath, $Json, [System.Text.UTF8Encoding]::new($false))
        }

        $openItem = @"
---
id: ARC921-alpha-issue
kind: def
state: open
status_text: open
title: Alpha issue
date: 2026-12-01
track: architecture
priority: medium
effort: S
rationale: alpha rationale
evidence: alpha evidence
action: alpha action
---

- Function: SQLAlpha
- Task: open-task
"@
        $resolvedItem = @"
---
id: ARC922-beta-issue
kind: def
state: resolved
status_text: resolved (2026-12-03)
title: Beta issue
date: 2026-12-02
track: architecture
---

- Function: SQLBeta
"@
        Set-ItemFile 'ARC921-alpha-issue.md' $openItem
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue ($result.Errors.Count -eq 0) 'clean' ("expected no errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS clean'

        # --- unknown-state --------------------------------------------------
        Set-ItemFile 'ARC922-beta-issue.md' ($resolvedItem -replace 'state: resolved', 'state: bogus')
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "unknown state 'bogus'" }).Count -eq 1) 'unknown-state' 'an unknown state is an error'
        Write-Host 'PASS unknown-state'
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem

        # --- missing-verdict -------------------------------------------------
        Set-ItemFile 'ARC921-alpha-issue.md' ($openItem -replace 'rationale: alpha rationale\n', '')
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match 'missing verdict field\(s\): rationale' }).Count -eq 1) 'missing-verdict' 'a non-terminal item without a verdict is an error'
        Write-Host 'PASS missing-verdict'
        Set-ItemFile 'ARC921-alpha-issue.md' $openItem

        # --- status-mismatch -------------------------------------------------
        Set-ItemFile 'ARC922-beta-issue.md' ($resolvedItem -replace 'status_text: resolved \(2026-12-03\)', 'status_text: open')
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match 'disagrees with status_text' }).Count -eq 1) 'status-mismatch' 'state and status_text must agree'
        Write-Host 'PASS status-mismatch'
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem

        # --- wrong-bucket ----------------------------------------------------
        Remove-Item -LiteralPath (Get-ItemPath -Name 'ARC922-beta-issue.md') -Force
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem -Bucket '2026-11'
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "item is in bucket '2026-11'" }).Count -eq 1) 'wrong-bucket' 'an item in the wrong month bucket is an error'
        Write-Host 'PASS wrong-bucket'
        Remove-Item -LiteralPath (Join-Path (Join-Path $itemsDir '2026-11') 'ARC922-beta-issue.md') -Force
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem
        Update-Views

        # --- stale-view ------------------------------------------------------
        Update-Views
        $csvPath = Join-Path $repo 'docs\tracking\items.csv'
        [System.IO.File]::AppendAllText($csvPath, "`nstale`n")
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match 'stale generated view: docs/tracking/items.csv' }).Count -eq 1) 'stale-view' 'a stale generated view is an error'
        Write-Host 'PASS stale-view'
        Update-Views

        # --- duplicate-id ----------------------------------------------------
        Set-ItemFile 'ARC921-alpha-issue-copy.md' $openItem
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match 'duplicate item id' }).Count -eq 1) 'duplicate-id' 'a duplicate item id is an error'
        Write-Host 'PASS duplicate-id'
        Remove-Item -LiteralPath (Get-ItemPath -Name 'ARC921-alpha-issue-copy.md') -Force
        Update-Views

        # --- done-task-link --------------------------------------------------
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"done","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "is done; close the item" }).Count -eq 1) 'done-task-link' 'a non-terminal item linked only to a done task is an error'
        Write-Host 'PASS done-task-link'

        # --- missing-task ----------------------------------------------------
        Set-Queue '{"version":1,"tasks":[]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "is not in the queue" }).Count -eq 1) 'missing-task' 'a missing task link is an error'
        Write-Host 'PASS missing-task'
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'

        # --- closes-any-kind -------------------------------------------------
        $issueItem = @"
---
id: TST921-issue-item
kind: issue
state: open
status_text: open
title: Issue item
date: 2026-12-01
track: architecture
priority: high
effort: S
rationale: issue rationale
evidence: issue evidence
action: issue action
---
"@
        Set-ItemFile 'TST921-issue-item.md' $issueItem
        Update-Views
        Set-Queue '{"version":1,"tasks":[{"id":"group","title":"Group","status":"done","goal":"work","closes":["TST921-issue-item"]}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "TST921-issue-item: done task 'group' lists it in closes" }).Count -eq 1) 'closes-any-kind' 'a done task closing a non-def item is an error'
        Write-Host 'PASS closes-any-kind'

        # --- closes-unknown --------------------------------------------------
        Set-Queue '{"version":1,"tasks":[{"id":"group","title":"Group","status":"pending","goal":"work","closes":["NOPE"]}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "closes entry 'NOPE' is not a tracking item id" }).Count -eq 1) 'closes-unknown' 'an unknown closes id is an error'
        Write-Host 'PASS closes-unknown'

        # --- implicit-task-link ----------------------------------------------
        $implicitItem = @"
---
id: TST922-implicit-item
kind: issue
state: open
status_text: open
title: Implicit item
date: 2026-12-01
track: architecture
priority: medium
effort: S
rationale: implicit rationale
evidence: implicit evidence
action: implicit action
---
"@
        Set-ItemFile 'TST922-implicit-item.md' $implicitItem
        Update-Views
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"TST922-implicit-item","title":"Implicit","status":"pending","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue ($result.Errors.Count -eq 0) 'implicit-task-link' ("expected no errors, got: " + ($result.Errors -join '; '))
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"TST922-implicit-item","title":"Implicit","status":"done","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "TST922-implicit-item: - Task 'TST922-implicit-item' is done; close the item" }).Count -eq 1) 'implicit-task-link' 'a done task whose id is the item id requires closing the item'
        Write-Host 'PASS implicit-task-link'
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'

        # --- task-scope-ignores-other-done -----------------------------------
        $otherItem = @"
---
id: DP931-other-lane-item
kind: issue
state: open
status_text: open
title: Other lane item
date: 2026-12-01
track: architecture
priority: medium
effort: S
rationale: other rationale
evidence: other evidence
action: other action
---

- Task: DP931-other-lane-item
"@
        $ownItem = @"
---
id: MEM931-current-task-item
kind: issue
state: open
status_text: open
title: Current task item
date: 2026-12-01
track: architecture
priority: medium
effort: S
rationale: own rationale
evidence: own evidence
action: own action
---

- Task: MEM931-current-task-item
"@
        Set-ItemFile 'DP931-other-lane-item.md' $otherItem
        Set-ItemFile 'MEM931-current-task-item.md' $ownItem
        Update-Views
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"DP931-other-lane-item","title":"Other","status":"done","goal":"work"},{"id":"MEM931-current-task-item","title":"Current","status":"pending","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef '' -TaskId ''
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "DP931-other-lane-item: - Task 'DP931-other-lane-item' is done; close the item" }).Count -eq 1) 'task-scope-ignores-other-done' 'an unscoped check still fails another done task'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef '' -TaskId 'MEM931-current-task-item'
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "DP931-other-lane-item:" }).Count -eq 0) 'task-scope-ignores-other-done' ("scoped check must ignore another task's done row; got: " + ($result.Errors -join '; '))
        Assert-TrackingTrue ($result.Errors.Count -eq 0) 'task-scope-ignores-other-done' ("expected no scoped errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS task-scope-ignores-other-done'

        # --- task-scope-catches-own-done -------------------------------------
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"DP931-other-lane-item","title":"Other","status":"done","goal":"work"},{"id":"MEM931-current-task-item","title":"Current","status":"done","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef '' -TaskId 'MEM931-current-task-item'
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "MEM931-current-task-item: - Task 'MEM931-current-task-item' is done; close the item" }).Count -eq 1) 'task-scope-catches-own-done' 'the current task still fails when its own item stays open'
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "DP931-other-lane-item:" }).Count -eq 0) 'task-scope-catches-own-done' 'another task remains out of scope'
        Write-Host 'PASS task-scope-catches-own-done'

        # --- task-scope-changed-item -----------------------------------------
        & git -C $repo init --quiet 2>$null | Out-Null
        & git -C $repo config user.email 'selftest@example.invalid' 2>$null | Out-Null
        & git -C $repo config user.name 'selftest' 2>$null | Out-Null
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"DP931-other-lane-item","title":"Other","status":"pending","goal":"work"},{"id":"MEM931-current-task-item","title":"Current","status":"pending","goal":"work"}]}'
        Update-Views
        & git -C $repo add -A 2>$null | Out-Null
        & git -C $repo commit --quiet -m 'scope-base' 2>$null | Out-Null
        $unchanged = Get-TrackingChangedItemIds -RepoRoot $repo -BaselineRef 'HEAD'
        Assert-TrackingTrue ($unchanged.Count -eq 0) 'task-scope-changed-item' 'no tracking item files changed since HEAD'
        $dp7Touched = $otherItem -replace 'Other lane item', 'Other lane item edited'
        Set-ItemFile 'DP931-other-lane-item.md' $dp7Touched
        Update-Views
        $changedIds = Get-TrackingChangedItemIds -RepoRoot $repo -BaselineRef 'HEAD'
        Assert-TrackingTrue ($changedIds.Contains('DP931-other-lane-item')) 'task-scope-changed-item' ("expected DP931-other-lane-item in changed ids; got: " + (@($changedIds) -join ', '))
        Assert-TrackingTrue ($changedIds -is [System.Collections.Generic.HashSet[string]]) 'task-scope-changed-item' 'changed ids must stay a set, not unroll to a string'
        Assert-TrackingTrue (-not $changedIds.Contains('DP')) 'task-scope-changed-item' 'a single changed id must not match by substring'
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"DP931-other-lane-item","title":"Other","status":"done","goal":"work"},{"id":"MEM931-current-task-item","title":"Current","status":"pending","goal":"work"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef 'HEAD' -TaskId 'MEM931-current-task-item'
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "DP931-other-lane-item: - Task 'DP931-other-lane-item' is done; close the item" }).Count -eq 1) 'task-scope-changed-item' 'a changed item stays in the current task scope'
        Write-Host 'PASS task-scope-changed-item'

        # --- task-scope-open-link-warning ------------------------------------
        Remove-Item -LiteralPath (Get-ItemPath -Name 'MEM931-current-task-item.md') -Force
        Set-ItemFile 'DP931-other-lane-item.md' $otherItem
        Update-Views
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"},{"id":"DP931-other-lane-item","title":"Other","status":"pending","goal":"work"},{"id":"MEM931-current-task-item","title":"Current","status":"done","goal":"mentions ARC921-alpha-issue"}]}'
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $false -RequireAllOpen $false -BaselineRef '' -TaskId 'MEM931-current-task-item'
        Assert-TrackingTrue (@($result.Warnings | Where-Object { $_ -match "ARC921-alpha-issue: done task 'MEM931-current-task-item' mentions a non-terminal item" }).Count -eq 0) 'task-scope-open-link-warning' ("scoped done task must not warn about an item linked to another open task; got: " + ($result.Warnings -join '; '))
        Write-Host 'PASS task-scope-open-link-warning'
        Remove-Item -LiteralPath (Get-ItemPath -Name 'DP931-other-lane-item.md') -Force
        Update-Views
        Set-Queue '{"version":1,"tasks":[{"id":"open-task","title":"Open","status":"pending","goal":"work"}]}'

        # --- baseline-missing ------------------------------------------------
        & git -C $repo init --quiet 2>$null | Out-Null
        & git -C $repo config user.email 'selftest@example.invalid' 2>$null | Out-Null
        & git -C $repo config user.name 'selftest' 2>$null | Out-Null
        & git -C $repo add -A 2>$null | Out-Null
        & git -C $repo commit --quiet -m 'baseline' 2>$null | Out-Null
        Remove-Item -LiteralPath (Get-ItemPath -Name 'ARC922-beta-issue.md') -Force
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef 'HEAD'
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "baseline item 'ARC922-beta-issue' is missing" }).Count -eq 1) 'baseline-missing' 'a dropped baseline item is an error'
        Write-Host 'PASS baseline-missing'

        # --- baseline-renamed ------------------------------------------------
        Set-ItemFile 'ARC922-beta-issue.md' $resolvedItem
        Set-ItemFile 'OLD-1.md' ($openItem -replace 'id: ARC921-alpha-issue', 'id: OLD-1')
        Update-Views
        & git -C $repo add -A 2>$null | Out-Null
        & git -C $repo commit --quiet -m 'pre-rename' 2>$null | Out-Null
        $preRename = (& git -C $repo rev-parse HEAD 2>$null | Select-Object -First 1)
        Remove-Item -LiteralPath (Get-ItemPath -Name 'OLD-1.md') -Force
        $migrationPath = Join-Path $repo 'docs\tracking\id-migration-2027-01.md'
        [System.IO.File]::WriteAllText($migrationPath, "| Old | New |`n| --- | --- |`n| ``OLD-1`` | ``ARC921-alpha-issue`` |`n", [System.Text.UTF8Encoding]::new($false))
        Update-Views
        $result = Invoke-TrackingCheck -RepoRoot $repo -QueuePath $queuePath -SkipQueue $true -RequireAllOpen $false -BaselineRef $preRename
        Assert-TrackingTrue (@($result.Errors | Where-Object { $_ -match "baseline item 'OLD-1' is missing" }).Count -eq 0) 'baseline-renamed' ("a renamed baseline item must resolve through the migration map; got: " + ($result.Errors -join '; '))
        Assert-TrackingTrue ($result.Errors.Count -eq 0) 'baseline-renamed' ("expected no errors, got: " + ($result.Errors -join '; '))
        Write-Host 'PASS baseline-renamed'

        Write-Host 'all check-tracking self-tests passed'
    } finally {
        Remove-Item -LiteralPath $testDir -Recurse -Force -ErrorAction SilentlyContinue
    }
}
