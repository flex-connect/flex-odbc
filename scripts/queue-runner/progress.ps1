
function Write-Tail($text, [int]$Lines = 8) {
    if (-not $text) { return }
    ($text -split "`r?`n" | Where-Object { $_ } | Select-Object -Last $Lines) | ForEach-Object { Write-Host "    $_" }
}

function Format-TimeSpan($Span) {
    if ($null -eq $Span -or $Span.TotalSeconds -lt 0) { return '-' }
    $total = [int][Math]::Round($Span.TotalSeconds)
    $hours = [int][Math]::Floor($total / 3600)
    $minutes = [int][Math]::Floor(($total % 3600) / 60)
    $seconds = $total % 60
    if ($hours -gt 0) { return ('{0}:{1:00}:{2:00}' -f $hours, $minutes, $seconds) }
    ('{0:00}:{1:00}' -f $minutes, $seconds)
}

function Get-TaskProgress($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return @() }
    @($Task.progress |
        Where-Object { $_ -and $_.at -and $_.event } |
        Sort-Object -Property @{ Expression = { try { ConvertTo-UtcDateTime $_.at } catch { [DateTime]::MaxValue } } })
}

function Get-ProgressTime($Entry) {
    ConvertTo-UtcDateTime $Entry.at
}

function Get-FirstProgressIndex($Entries, [string]$Event) {
    for ($i = 0; $i -lt $Entries.Count; $i++) {
        if ([string]$Entries[$i].event -eq $Event) { return $i }
    }
    -1
}

function Get-LastProgressIndex($Entries, [string]$Event) {
    for ($i = $Entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$Entries[$i].event -eq $Event) { return $i }
    }
    -1
}

function Get-ProgressInterval($Entries, [int]$FromIndex, [int]$ToIndex) {
    if ($FromIndex -lt 0 -or $ToIndex -lt 0 -or $ToIndex -le $FromIndex) { return $null }
    try { return (Get-ProgressTime $Entries[$ToIndex]) - (Get-ProgressTime $Entries[$FromIndex]) } catch { return $null }
}

function Get-PrCommitHash([string]$Pr) {
    if ($Pr -notmatch '(\d+)\s*$') { return '' }
    $number = $Matches[1]
    if ($script:PrCommitCache.ContainsKey($number)) { return [string]$script:PrCommitCache[$number] }
    $hash = ''
    try {
        $found = & git -C $script:RepoRoot log --all --format='%H' --fixed-strings --grep="(#$number)" 2>$null
        if ($LASTEXITCODE -eq 0 -and $found) {
            $hash = [string](@($found | Where-Object { $_ })[0]).Trim()
        }
    } catch { }
    $script:PrCommitCache[$number] = $hash
    $hash
}

function Get-TaskSamplesFlag($Task) {
    if (-not $Task.pr) { return 'unknown' }
    $hash = Get-PrCommitHash ([string]$Task.pr)
    if (-not $hash) { return 'unknown' }
    try {
        $files = & git -C $script:RepoRoot show --pretty=format: --name-only $hash 2>$null
        if ($LASTEXITCODE -ne 0) { return 'unknown' }
        foreach ($file in $files) {
            if ($file -and ([string]$file).StartsWith('samples/')) { return 'yes' }
        }
        return 'no'
    } catch { return 'unknown' }
}

function Get-AttemptSummary($Attempt) {
    $coderEvents = @('sdk-implemented', 'mock-implemented', 'sample-rust', 'sample-csharp', 'sample-java', 'gate-start', 'gate-done')
    if ($null -eq $Attempt -or $Attempt.Count -eq 0) {
        return [pscustomobject]@{ Text = ('setup - | fixture - | coder - | review - | delivery - | coder-events 0/{0}' -f $coderEvents.Count) }
    }
    $last = $Attempt.Count - 1
    $testerIndex = Get-FirstProgressIndex $Attempt 'tester-start'
    $coderIndex = Get-FirstProgressIndex $Attempt 'coder-start'
    if ($coderIndex -lt 0) { $coderIndex = Get-FirstProgressIndex $Attempt 'fixture-committed' }
    if ($coderIndex -lt 0) { $coderIndex = Get-FirstProgressIndex $Attempt 'coder-implemented' }
    $reviewerIndex = Get-FirstProgressIndex $Attempt 'reviewer-start'
    $reviewedIndex = Get-LastProgressIndex $Attempt 'reviewed'
    $gateDoneIndex = Get-LastProgressIndex $Attempt 'gate-done'
    $prIndex = Get-LastProgressIndex $Attempt 'pr-submitted'
    $mergedIndex = Get-LastProgressIndex $Attempt 'merged'
    $coderImplementedIndex = Get-LastProgressIndex $Attempt 'coder-implemented'

    $coderEnd = -1
    foreach ($candidate in @($gateDoneIndex, $reviewerIndex, $coderImplementedIndex, $prIndex, $mergedIndex, $last)) {
        if ($candidate -gt $coderIndex) { $coderEnd = $candidate; break }
    }
    $reviewStart = $reviewerIndex
    $reviewEnd = -1
    foreach ($candidate in @($reviewedIndex, $prIndex, $mergedIndex)) {
        if ($candidate -gt $reviewStart) { $reviewEnd = $candidate; break }
    }
    $deliveryEnd = if ($mergedIndex -gt $prIndex) { $mergedIndex } else { -1 }

    $parts = @()
    $parts += ('setup {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt 0 $testerIndex)))
    $parts += ('fixture {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $testerIndex $coderIndex)))
    $parts += ('coder {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $coderIndex $coderEnd)))
    $parts += ('review {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $reviewStart $reviewEnd)))
    $parts += ('delivery {0}' -f (Format-TimeSpan (Get-ProgressInterval $Attempt $prIndex $deliveryEnd)))
    $present = @($Attempt | Where-Object { $coderEvents -contains ([string]$_.event) } | ForEach-Object { [string]$_.event } | Sort-Object -Unique).Count
    $parts += 'coder-events {0}/{1}' -f $present, $coderEvents.Count
    [pscustomobject]@{ Text = ($parts -join ' | ') }
}

function Test-ProgressCheckWaitDetail([string]$Detail) {
    if (-not $Detail) { return $false }
    ($Detail -match 'no checks in rollup') -or
    ($Detail -match 'could not read the check rollup') -or
    ($Detail -match 'checks still pending') -or
    ($Detail -match '\b(IN_PROGRESS|QUEUED|PENDING|EXPECTED)\b')
}

function Test-ProgressRemediationEvent([string]$Event) {
    if (-not $Event) { return $false }
    $Event -match '^(ci[-_]fix|coder|architect|review|gate|fixture|implemented|resume|operator-handback)'
}

# The failing context names in a `PR #N checks failed: a FAILURE, b FAILURE`
# detail, so a retired-context check does not parse timestamps or the PR text.
function Get-ProgressFailingContexts([string]$Detail) {
    if (-not $Detail) { return @() }
    $marker = 'checks failed:'
    $index = $Detail.IndexOf($marker)
    if ($index -lt 0) { return @() }
    $tail = $Detail.Substring($index + $marker.Length)
    @($tail -split ',' | ForEach-Object {
        $token = (@($_.Trim() -split '\s+') | Select-Object -First 1)
        if ($token) { [string]$token }
    } | Where-Object { $_ })
}

function Test-ProgressAllContextsRetired([string[]]$Contexts) {
    $items = @($Contexts | Where-Object { $_ })
    if ($items.Count -eq 0) { return $false }
    foreach ($context in $items) {
        if ($script:RetiredCheckContexts -notcontains $context) { return $false }
    }
    $true
}

# The PR number in a progress detail (`PR #246 checks failed: ...`). Older
# records may omit it; two unknown numbers stay permissive.
function Get-ProgressDetailPrNumber([string]$Detail) {
    if ($Detail -match 'PR #(\d+)') { return $Matches[1] }
    ''
}

# The first checks-passed/merged after one failure that belongs to the same PR
# when both numbers are known. Returns -1 when the failure never recovered.
function Find-ProgressRecovery($Entries, [int]$FromIndex, [string]$PrNumber) {
    for ($j = $FromIndex + 1; $j -lt $Entries.Count; $j++) {
        $event = [string]$Entries[$j].event
        if ($event -ne 'checks-passed' -and $event -ne 'merged') { continue }
        $candidate = Get-ProgressDetailPrNumber ([string]$Entries[$j].detail)
        if ($PrNumber -and $candidate -and $PrNumber -ne $candidate) { continue }
        return $j
    }
    -1
}

function Get-ProgressDeliveryClassification($Task) {
    $entries = @(Get-TaskProgress $Task)
    $failures = @()
    for ($i = 0; $i -lt $entries.Count; $i++) {
        if ([string]$entries[$i].event -eq 'checks-failed') { $failures += $i }
    }
    if ($failures.Count -eq 0) { return $null }

    $events = @()
    $recovered = $true
    foreach ($index in $failures) {
        $detail = [string]$entries[$index].detail
        $recovery = Find-ProgressRecovery $entries $index (Get-ProgressDetailPrNumber $detail)
        if ($recovery -lt 0) { $recovered = $false }
        if (Test-ProgressCheckWaitDetail $detail) {
            $category = 'check-wait'
        } else {
            $remediation = $false
            if ($recovery -ge 0) {
                for ($j = $index + 1; $j -lt $recovery; $j++) {
                    if (Test-ProgressRemediationEvent ([string]$entries[$j].event)) { $remediation = $true; break }
                }
            }
            if ($recovery -ge 0 -and $remediation) {
                $category = 'real'
            } elseif ($recovery -ge 0) {
                $category = 'retried'
            } elseif (Test-ProgressAllContextsRetired (@(Get-ProgressFailingContexts $detail))) {
                $category = 'superseded'
            } else {
                $category = 'open'
            }
        }
        $events += [pscustomobject]@{ Index = $index; Category = $category; Detail = $detail }
    }

    [pscustomobject]@{
        FirstRun  = [string]$events[0].Category
        Events    = @($events)
        Recovered = $recovered
    }
}

function Format-ChecksClassification($Classification) {
    $counts = @{ real = 0; retried = 0; 'check-wait' = 0; superseded = 0; open = 0 }
    foreach ($event in @($Classification.Events)) {
        $counts[[string]$event.Category] = $counts[[string]$event.Category] + 1
    }
    $state = if ($Classification.Recovered) { 'recovered' } else { 'unrecovered' }
    'checks: first-run={0} | real {1}, retried {2}, check-wait {3}, superseded {4}, open {5} | {6}' -f `
        $Classification.FirstRun, $counts['real'], $counts['retried'], $counts['check-wait'], `
        $counts['superseded'], $counts['open'], $state
}

function Get-ChecksSummaryText($Classifications) {
    $items = @($Classifications | Where-Object { $null -ne $_ })
    if ($items.Count -eq 0) { return '' }
    $first = @{ real = 0; retried = 0; 'check-wait' = 0; superseded = 0; open = 0 }
    $events = @{ real = 0; retried = 0; 'check-wait' = 0; superseded = 0; open = 0 }
    $recovered = 0
    foreach ($item in $items) {
        $first[[string]$item.FirstRun] = $first[[string]$item.FirstRun] + 1
        if ($item.Recovered) { $recovered = $recovered + 1 }
        foreach ($event in @($item.Events)) {
            $events[[string]$event.Category] = $events[[string]$event.Category] + 1
        }
    }
    'checks summary: {0} delivery(s) with a failure | first-run real {1}, retried {2}, check-wait {3}, superseded {4}, open {5} | events real {6}, retried {7}, check-wait {8}, superseded {9}, open {10} | recovered {11}/{12}' -f `
        $items.Count, $first['real'], $first['retried'], $first['check-wait'], $first['superseded'], $first['open'], `
        $events['real'], $events['retried'], $events['check-wait'], $events['superseded'], $events['open'], `
        $recovered, $items.Count
}

function Write-ChecksSummary($Classifications) {
    $text = Get-ChecksSummaryText $Classifications
    if (-not $text) { return }
    Write-Host ''
    Write-Host $text
}

function Write-CompletionSummary([string]$TaskId, $StartedAt) {
    try {
        $task = Find-Task (Read-Queue) $TaskId
        if (-not $task) { return }
        $entries = Get-TaskProgress $task
        $attempt = @()
        if ($entries.Count -gt 0) {
            $start = Get-LastProgressIndex $entries 'claimed'
            if ($start -lt 0) { $start = 0 }
            $attempt = @($entries[$start..($entries.Count - 1)])
        }
        $summary = Get-AttemptSummary $attempt
        $runtimeSpan = $null
        if ($StartedAt) {
            $runtimeSpan = [DateTime]::UtcNow - $StartedAt
        } else {
            # A resumed delivery-only attempt has no start time in memory. The
            # last claimed progress event marks this attempt; claimed_at is not
            # usable because every checkpoint refreshes it.
            $claimedIndex = Get-LastProgressIndex $entries 'claimed'
            if ($claimedIndex -ge 0) {
                try { $runtimeSpan = [DateTime]::UtcNow - (Get-ProgressTime $entries[$claimedIndex]) } catch { }
            }
        }
        $usageTotal = Format-UsageTotal $script:UsageTotals
        if ($usageTotal) { Write-RunnerLog $usageTotal 'runner' 'usage-total' }
        Write-RunnerLog $summary.Text 'runner' 'summary'
        Write-RunnerLog ('total elapsed {0}' -f (Format-TimeSpan $runtimeSpan)) 'runner' 'total'
        $prNumber = if ($task.pr) { ([string]$task.pr -replace '^.*/', '').Trim() } else { '' }
        $detail = [string]$task.status
        if ($prNumber) { $detail = '{0}, PR #{1}' -f $detail, $prNumber }
        $detail = '{0}, {1}' -f $detail, (Format-TimeSpan $runtimeSpan)
        Write-TaskBoundary 'end' $TaskId ([int]$task.attempts) $detail
    } catch { }
}

function Write-ProgressReport($Tasks, [int]$LaneFilter) {
    if ($Tasks.Count -eq 0) { Write-Host '(queue is empty)'; return }
    $printed = $false
    $classifications = @()
    foreach ($task in $Tasks) {
        $lane = Get-TaskLane $task
        if ($LaneFilter -and $lane -ne $LaneFilter) { continue }
        $printed = $true
        $entries = Get-TaskProgress $task
        $samples = Get-TaskSamplesFlag $task
        $pr = if ($task.pr) { [string]$task.pr } else { 'none' }
        Write-Host ''
        Write-Host ('{0}  {1}/{2}  pr {3}  samples={4}' -f $task.id, $task.status, $task.stage, $pr, $samples)
        if ($entries.Count -eq 0) { Write-Host '  (no progress events)'; continue }

        for ($i = 0; $i -lt $entries.Count; $i++) {
            $entry = $entries[$i]
            try { $at = Get-ProgressTime $entry } catch { continue }
            if ($i -eq 0) {
                Write-Host ('  {0}Z  {1}' -f $at.ToString('MM-dd HH:mm:ss'), $entry.event)
                continue
            }
            try { $previous = Get-ProgressTime $entries[$i - 1] } catch { continue }
            $detail = ([string]$entry.detail -replace '\s+', ' ')
            if ($detail.Length -gt 60) { $detail = $detail.Substring(0, 57) + '...' }
            Write-Host ('  +{0}  {1,-18} {2}' -f (Format-TimeSpan ($at - $previous)), $entry.event, $detail)
        }

        $start = Get-LastProgressIndex $entries 'claimed'
        if ($start -lt 0) { $start = 0 }
        $attempt = @($entries[$start..($entries.Count - 1)])
        $summary = Get-AttemptSummary $attempt
        Write-Host ('  summary: {0}' -f $summary.Text)
        $classification = Get-ProgressDeliveryClassification $task
        if ($null -ne $classification) {
            $classifications += $classification
            Write-Host ('  ' + (Format-ChecksClassification $classification))
        }
    }
    Write-ChecksSummary $classifications
    if (-not $printed) { Write-Host '(no tasks in the selected lane)' }
}

function Get-DependencyOrder($Tasks) {
    $remaining = [System.Collections.Generic.List[object]]::new()
    foreach ($task in @($Tasks)) { [void]$remaining.Add($task) }
    $laneIds = @{}
    foreach ($task in @($Tasks)) { $laneIds[[string]$task.id] = $true }
    $emitted = @{}
    $ordered = [System.Collections.Generic.List[object]]::new()
    while ($remaining.Count -gt 0) {
        $picked = $null
        foreach ($task in $remaining) {
            $ready = $true
            if ($task.PSObject.Properties['depends_on'] -and $task.depends_on) {
                foreach ($dependency in @($task.depends_on)) {
                    $depId = [string]$dependency
                    if ($laneIds.ContainsKey($depId) -and -not $emitted.ContainsKey($depId)) {
                        $ready = $false
                        break
                    }
                }
            }
            if ($ready) { $picked = $task; break }
        }
        if (-not $picked) { $picked = $remaining[0] }
        [void]$ordered.Add($picked)
        $emitted[[string]$picked.id] = $true
        [void]$remaining.Remove($picked)
    }
    $ordered
}

function Test-TransitivelyDepends([string]$DependentId, [string]$AncestorId, $ById) {
    if (-not $DependentId -or -not $AncestorId) { return $false }
    $seen = @{}
    $stack = [System.Collections.Generic.Stack[string]]::new()
    [void]$stack.Push($DependentId)
    while ($stack.Count -gt 0) {
        $id = $stack.Pop()
        if ($seen.ContainsKey($id)) { continue }
        $seen[$id] = $true
        $task = $ById[$id]
        if (-not $task -or -not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
        foreach ($dependency in @($task.depends_on)) {
            $depId = [string]$dependency
            if ($depId -eq $AncestorId) { return $true }
            if ($ById.ContainsKey($depId)) { [void]$stack.Push($depId) }
        }
    }
    $false
}

# One lane's tasks in an order where every transitive provider in the lane comes
# first, including a dependency that routes through the other lane. The existing
# selection order is kept among tasks no dependency constrains against each
# other. A task is pickable only when no other remaining task in the lane is its
# transitive provider; a cycle falls back to the first remaining, as
# Get-DependencyOrder does. Only the two-column grid uses this.
function Get-DiagramLaneOrder($Tasks, $ById) {
    $remaining = [System.Collections.Generic.List[object]]::new()
    foreach ($task in @($Tasks)) { [void]$remaining.Add($task) }
    $ordered = [System.Collections.Generic.List[object]]::new()
    while ($remaining.Count -gt 0) {
        $picked = $null
        foreach ($task in $remaining) {
            $blocked = $false
            foreach ($other in $remaining) {
                if ([string]$task.id -eq [string]$other.id) { continue }
                if (Test-TransitivelyDepends ([string]$task.id) ([string]$other.id) $ById) {
                    $blocked = $true
                    break
                }
            }
            if (-not $blocked) { $picked = $task; break }
        }
        if (-not $picked) { $picked = $remaining[0] }
        [void]$ordered.Add($picked)
        [void]$remaining.Remove($picked)
    }
    $ordered
}

# One lane's rendered cell: the LANE header is separate, so the cell holds the
# task rows, their within-lane v connectors, and a trailing blank line.
# LineById maps a task id to the index of its row so a cross-lane edge can find
# its provider and dependent.
function Get-DiagramLaneCell($SelectedIds, $ById, [int]$Lane) {
    $laneTasks = @($SelectedIds | ForEach-Object { $ById[$_] } |
        Where-Object { $null -ne $_ -and (Get-TaskLane $_) -eq $Lane })
    $lines = [System.Collections.Generic.List[string]]::new()
    $lineById = @{}
    if ($laneTasks.Count -eq 0) {
        $lines.Add('  (no tasks)')
        $lines.Add('')
        return @{ Lines = $lines; LineById = $lineById }
    }
    $ordered = Get-DependencyOrder $laneTasks
    for ($i = 0; $i -lt $ordered.Count; $i++) {
        $task = $ordered[$i]
        $status = Get-TaskDisplayState $task
        $stage = if ($task.stage) { [string]$task.stage } else { '-' }
        $attempts = if ($null -ne $task.attempts) { [int]$task.attempts } else { 0 }
        $lineById[[string]$task.id] = $lines.Count
        $lines.Add(('  [{0}] {1}  stage {2}  attempts {3}' -f $status, $task.id, $stage, $attempts))
        if ($i -lt $ordered.Count - 1) {
            $next = $ordered[$i + 1]
            if (Test-TransitivelyDepends ([string]$next.id) ([string]$task.id) $ById) {
                $lines.Add('     v')
            }
        }
    }
    $lines.Add('')
    @{ Lines = $lines; LineById = $lineById }
}

function Get-DiagramLines($Tasks, [int]$LaneFilter, [bool]$All) {
    $allTasks = @($Tasks)
    $byId = @{}
    foreach ($task in $allTasks) { if ($task.id) { $byId[[string]$task.id] = $task } }

    $selectedIds = [System.Collections.Generic.List[string]]::new()
    $selected = @{}

    if ($All) {
        foreach ($task in $allTasks) {
            if ($LaneFilter -and (Get-TaskLane $task) -ne $LaneFilter) { continue }
            $id = [string]$task.id
            if (-not $id -or $selected.ContainsKey($id)) { continue }
            $selected[$id] = $true
            [void]$selectedIds.Add($id)
        }
    } else {
        foreach ($task in $allTasks) {
            if ($LaneFilter -and (Get-TaskLane $task) -ne $LaneFilter) { continue }
            if ($task.status -eq 'done') { continue }
            $id = [string]$task.id
            if (-not $id -or $selected.ContainsKey($id)) { continue }
            $selected[$id] = $true
            [void]$selectedIds.Add($id)
        }
        $pending = [System.Collections.Generic.Queue[string]]::new()
        foreach ($id in @($selectedIds)) { $pending.Enqueue($id) }
        while ($pending.Count -gt 0) {
            $id = $pending.Dequeue()
            $task = $byId[$id]
            if (-not $task -or -not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
            foreach ($dependency in @($task.depends_on)) {
                $depId = [string]$dependency
                if ($selected.ContainsKey($depId)) { continue }
                if (-not $byId.ContainsKey($depId)) { continue }
                # A finished dependency is already satisfied and irrelevant to
                # the default unfinished-task view.
                if ([string]$byId[$depId].status -eq 'done') { continue }
                $selected[$depId] = $true
                [void]$selectedIds.Add($depId)
                $pending.Enqueue($depId)
            }
        }
    }

    # Cross-lane edges in selection order, then depends_on order. An edge is
    # drawn only when both endpoints are rendered; otherwise it stays in the
    # text list. The dependent is named even when its provider was not selected
    # (for example -All with -QueueNumber N).
    $lanes = if ($LaneFilter) { @($LaneFilter) } else { @(1, 2) }
    $crossEdges = [System.Collections.Generic.List[object]]::new()
    foreach ($id in $selectedIds) {
        $task = $byId[$id]
        if (-not $task.PSObject.Properties['depends_on'] -or -not $task.depends_on) { continue }
        $lane = Get-TaskLane $task
        foreach ($dependency in @($task.depends_on)) {
            $depId = [string]$dependency
            if (-not $byId.ContainsKey($depId)) { continue }
            $depTask = $byId[$depId]
            if (-not $All -and [string]$depTask.status -eq 'done') { continue }
            $depLane = Get-TaskLane $depTask
            if ($depLane -eq $lane) { continue }
            # Transitive reduction: when another dependency of this task already
            # waits on the provider, this edge is implied by that path and is
            # not drawn (only the nearest provider on the path is).
            $redundant = $false
            foreach ($other in @($task.depends_on)) {
                $otherId = [string]$other
                if ($otherId -eq $depId -or -not $byId.ContainsKey($otherId)) { continue }
                if (Test-TransitivelyDepends $otherId $depId $byId) { $redundant = $true; break }
            }
            if ($redundant) { continue }
            $providerRendered = $selected.ContainsKey($depId) -and ($lanes -contains $depLane)
            [void]$crossEdges.Add([pscustomobject]@{
                Dependent = $task
                Provider = $depTask
                DependentLane = $lane
                ProviderLane = $depLane
                Drawn = ($LaneFilter -eq 0 -and $providerRendered)
                ProviderRow = $null
                DependentRow = $null
                Column = 0
            })
        }
    }

    $lines = [System.Collections.Generic.List[string]]::new()
    if ($LaneFilter) {
        $cell = Get-DiagramLaneCell $selectedIds $byId $LaneFilter
        $lines.Add(('LANE {0}' -f $LaneFilter))
        foreach ($line in $cell.Lines) { $lines.Add($line) }
    } else {
        # One shared row grid: every rendered task sits on a row of the same
        # grid, so a cross-lane dependent can share its provider's row instead
        # of climbing a riser from an independently laid out lane.
        $laneOrder = @{}
        $laneSpacing = @{}
        foreach ($lane in @(1, 2)) {
            $laneTasks = @($selectedIds | ForEach-Object { $byId[$_] } |
                Where-Object { $null -ne $_ -and (Get-TaskLane $_) -eq $lane })
            $ordered = @(Get-DiagramLaneOrder $laneTasks $byId)
            $laneOrder[$lane] = @($ordered | ForEach-Object { [string]$_.id })
            $laneSpacing[$lane] = @{}
            for ($i = 1; $i -lt $ordered.Count; $i++) {
                $laneSpacing[$lane][$i] = if (Test-TransitivelyDepends ([string]$ordered[$i].id) ([string]$ordered[$i - 1].id) $byId) { 2 } else { 1 }
            }
        }

        # Natural rows: a lane's first task at 0, each next task one row below
        # the previous, or two when it transitively waits on it so the v
        # connector keeps a row of its own.
        $rowById = @{}
        foreach ($lane in @(1, 2)) {
            $row = 0
            $ids = @($laneOrder[$lane])
            for ($i = 0; $i -lt $ids.Count; $i++) {
                if ($i -gt 0) { $row += [int]$laneSpacing[$lane][$i] }
                $rowById[$ids[$i]] = $row
            }
        }
        $naturalRowById = @{}
        foreach ($id in @($rowById.Keys)) { $naturalRowById[$id] = [int]$rowById[$id] }

        $drawn = @($crossEdges | Where-Object { $_.Drawn })

        # Rows only ever increase. Repeat the within-lane spacing and the
        # cross-lane placement until no row moves: no dependent sits above its
        # provider, a dependent that would otherwise sit above its provider is
        # pushed down to the provider's row when that row is free in its own
        # lane (a later task in the lane yields to the spacing pass), otherwise
        # to the nearest free row below; one already below stays below, and a
        # multi-row edge keeps a free row between its endpoints.
        $laneIndex = @{ 1 = @{}; 2 = @{} }
        foreach ($lane in @(1, 2)) {
            $ids = @($laneOrder[$lane])
            for ($i = 0; $i -lt $ids.Count; $i++) { $laneIndex[$lane][$ids[$i]] = $i }
        }
        $converged = $false
        $maxIter = 4 * $allTasks.Count + 8
        for ($iter = 0; $iter -lt $maxIter; $iter++) {
            $changed = $false
            foreach ($lane in @(1, 2)) {
                $ids = @($laneOrder[$lane])
                for ($i = 1; $i -lt $ids.Count; $i++) {
                    $need = [int]$rowById[$ids[$i - 1]] + [int]$laneSpacing[$lane][$i]
                    if ([int]$rowById[$ids[$i]] -lt $need) {
                        $rowById[$ids[$i]] = $need
                        $changed = $true
                    }
                }
            }
            $laneRows = @{ 1 = @{}; 2 = @{} }
            foreach ($lane in @(1, 2)) {
                foreach ($id in @($laneOrder[$lane])) { $laneRows[$lane][[int]$rowById[$id]] = $id }
            }
            foreach ($edge in $drawn) {
                $providerRow = [int]$rowById[[string]$edge.Provider.id]
                $dependentId = [string]$edge.Dependent.id
                $dependentLane = [int]$edge.DependentLane
                $dependentRow = [int]$rowById[$dependentId]
                if ($dependentRow -lt $providerRow) {
                    $target = $providerRow
                } elseif ($dependentRow -eq $providerRow + 1) {
                    $target = $providerRow + 2
                } else {
                    continue
                }
                $free = $target
                while ($true) {
                    if ($free -ne $providerRow + 1) {
                        $occupant = $laneRows[$dependentLane][$free]
                        if ($null -eq $occupant -or [string]$occupant -eq $dependentId) { break }
                        # A task later in the dependent's lane moves below it in
                        # the spacing pass, so it does not block the row.
                        if ([int]$laneIndex[$dependentLane][[string]$occupant] -gt [int]$laneIndex[$dependentLane][$dependentId]) { break }
                    }
                    $free++
                }
                if ($free -ne $dependentRow) {
                    [void]$laneRows[$dependentLane].Remove([int]$dependentRow)
                    $laneRows[$dependentLane][[int]$free] = $dependentId
                    $rowById[$dependentId] = $free
                    $changed = $true
                }
            }
            if (-not $changed) { $converged = $true; break }
        }
        if (-not $converged) {
            # Only a cyclic or invalid queue (the normalizer rejects cycles)
            # can make the rows climb without settling. Fall back to each
            # lane's natural row so the grid stays bounded and a spanning
            # riser still renders instead of a truncated runaway column.
            foreach ($id in @($naturalRowById.Keys)) { $rowById[$id] = [int]$naturalRowById[$id] }
        }

        foreach ($edge in $drawn) {
            $providerId = [string]$edge.Provider.id
            $dependentId = [string]$edge.Dependent.id
            if (-not $rowById.ContainsKey($providerId) -or -not $rowById.ContainsKey($dependentId)) {
                $edge.Drawn = $false
                continue
            }
            $edge.ProviderRow = [int]$rowById[$providerId]
            $edge.DependentRow = [int]$rowById[$dependentId]
        }
        $drawn = @($drawn | Where-Object { $_.Drawn })

        # Task lines, each lane's v connectors, and the (no tasks)
        # placeholder are placed on their shared rows before the gutter is
        # painted.
        $leftText = @{}
        $rightText = @{}
        foreach ($lane in @(1, 2)) {
            $ids = @($laneOrder[$lane])
            $text = if ($lane -eq 1) { $leftText } else { $rightText }
            if ($ids.Count -eq 0) { $text[0] = '  (no tasks)' }
            foreach ($id in $ids) {
                $task = $byId[$id]
                $status = Get-TaskDisplayState $task
                $stage = if ($task.stage) { [string]$task.stage } else { '-' }
                $attempts = if ($null -ne $task.attempts) { [int]$task.attempts } else { 0 }
                $text[[int]$rowById[$id]] = ('  [{0}] {1}  stage {2}  attempts {3}' -f $status, $task.id, $stage, $attempts)
            }
            for ($i = 1; $i -lt $ids.Count; $i++) {
                if ([int]$laneSpacing[$lane][$i] -ne 2) { continue }
                $providerRow = [int]$rowById[$ids[$i - 1]]
                $dependentRow = [int]$rowById[$ids[$i]]
                for ($r = $providerRow + 1; $r -lt $dependentRow; $r++) {
                    $text[$r] = if ($r -eq $dependentRow - 1) { '     v' } else { '     |' }
                }
            }
        }

        $colWidth = 6
        foreach ($line in $leftText.Values) { if ($line.Length -gt $colWidth) { $colWidth = $line.Length } }

        # Each drawn edge owns one riser column. Left-lane (1 -> 2) edges take
        # the lowest columns and right-lane (2 -> 1) edges the highest, so a
        # left run and a right run on one row never meet.
        $gutter = [Math]::Max(4, 2 * $drawn.Count + 1)
        $rightStart = $colWidth + $gutter
        $leftRisers = @($drawn | Where-Object { $_.ProviderLane -eq 1 })
        $rightRisers = @($drawn | Where-Object { $_.ProviderLane -eq 2 })
        for ($k = 0; $k -lt $leftRisers.Count; $k++) { $leftRisers[$k].Column = $colWidth + 1 + $k }
        for ($j = 0; $j -lt $rightRisers.Count; $j++) { $rightRisers[$j].Column = $rightStart - 1 - $rightRisers.Count + $j }

        $rowCount = 1
        foreach ($row in @($leftText.Keys) + @($rightText.Keys)) {
            if ([int]$row + 1 -gt $rowCount) { $rowCount = [int]$row + 1 }
        }
        $grids = [System.Collections.Generic.List[char[]]]::new()
        for ($r = 0; $r -lt $rowCount; $r++) {
            $leftLine = if ($leftText.ContainsKey($r)) { [string]$leftText[$r] } else { '' }
            $rightLine = if ($rightText.ContainsKey($r)) { [string]$rightText[$r] } else { '' }
            $grid = [char[]]::new($rightStart + $rightLine.Length)
            for ($i = 0; $i -lt $grid.Length; $i++) { $grid[$i] = ' ' }
            for ($i = 0; $i -lt $leftLine.Length -and $i -lt $colWidth; $i++) { $grid[$i] = $leftLine[$i] }
            for ($i = 0; $i -lt $rightLine.Length; $i++) { $grid[$rightStart + $i] = $rightLine[$i] }
            [void]$grids.Add($grid)
        }

        # Three passes keep painting loss-free when two edges share a row: no
        # drawn edge loses an arrowhead or a + corner to a run painted later.
        # Pass 1 paints every horizontal - run, pass 2 every | riser, and pass 3
        # last paints every + corner and every < / > arrowhead.
        foreach ($edge in $drawn) {
            $providerRow = [int]$edge.ProviderRow
            $dependentRow = [int]$edge.DependentRow
            $column = [int]$edge.Column
            if ($edge.ProviderLane -eq 1) {
                if ($providerRow -eq $dependentRow) {
                    # One row: a single run from the left cell to the arrowhead.
                    for ($x = $colWidth; $x -lt $rightStart - 1; $x++) { $grids[$dependentRow][$x] = '-' }
                } else {
                    for ($x = $colWidth; $x -lt $column; $x++) { $grids[$providerRow][$x] = '-' }
                    for ($x = $column + 1; $x -lt $rightStart - 1; $x++) { $grids[$dependentRow][$x] = '-' }
                }
            } else {
                if ($providerRow -eq $dependentRow) {
                    for ($x = $colWidth + 1; $x -lt $rightStart; $x++) { $grids[$dependentRow][$x] = '-' }
                } else {
                    for ($x = $column + 1; $x -lt $rightStart; $x++) { $grids[$providerRow][$x] = '-' }
                    for ($x = $colWidth + 1; $x -lt $column; $x++) { $grids[$dependentRow][$x] = '-' }
                }
            }
        }
        foreach ($edge in $drawn) {
            $providerRow = [int]$edge.ProviderRow
            $dependentRow = [int]$edge.DependentRow
            if ($providerRow -eq $dependentRow) { continue }
            $top = [Math]::Min($providerRow, $dependentRow)
            $bottom = [Math]::Max($providerRow, $dependentRow)
            for ($r = $top + 1; $r -lt $bottom; $r++) { $grids[$r][$edge.Column] = '|' }
        }
        foreach ($edge in $drawn) {
            $providerRow = [int]$edge.ProviderRow
            $dependentRow = [int]$edge.DependentRow
            $column = [int]$edge.Column
            if ($edge.ProviderLane -eq 1) {
                if ($providerRow -eq $dependentRow) {
                    $grids[$dependentRow][$rightStart - 1] = '>'
                } else {
                    $grids[$providerRow][$column] = '+'
                    $grids[$dependentRow][$column] = '+'
                    $grids[$dependentRow][$rightStart - 1] = '>'
                }
            } else {
                if ($providerRow -eq $dependentRow) {
                    $grids[$dependentRow][$colWidth] = '<'
                } else {
                    $grids[$providerRow][$column] = '+'
                    $grids[$dependentRow][$colWidth] = '<'
                    $grids[$dependentRow][$column] = '+'
                }
            }
        }

        $header = ('LANE 1').PadRight($rightStart)
        $lines.Add($header + 'LANE 2')
        for ($r = 0; $r -lt $rowCount; $r++) { $lines.Add((-join $grids[$r]).TrimEnd()) }
        $lines.Add('')
    }

    $listed = @($crossEdges | Where-Object { -not $_.Drawn })
    if ($listed.Count -gt 0) {
        $lines.Add('CROSS-LANE')
        foreach ($edge in $listed) {
            $lines.Add(('  {0} (lane {1}) -> {2} (lane {3})' -f $edge.Dependent.id, $edge.DependentLane, $edge.Provider.id, $edge.ProviderLane))
        }
    }
    $lines
}

function Write-StatusDiagram($Tasks, [int]$LaneFilter, [bool]$All) {
    $lines = Get-DiagramLines $Tasks $LaneFilter $All
    Write-Host ''
    foreach ($line in $lines) { Write-Host $line }
}
