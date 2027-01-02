
function Assert-QueueNumber([int]$Number) {
    if ($Number -ne 1 -and $Number -ne 2) {
        throw "-QueueNumber must be 1 or 2 (got '$Number')."
    }
}

function Get-TaskLane($Task) {
    if (-not $Task.PSObject.Properties['queue'] -or $null -eq $Task.queue) { return 1 }
    $value = $Task.queue
    if ($value -is [bool] -or ($value -isnot [int] -and $value -isnot [long])) {
        throw "Task '$($Task.id)' has invalid queue '$value'; expected 1 or 2."
    }
    $lane = [int]$value
    if ($lane -ne 1 -and $lane -ne 2) {
        throw "Task '$($Task.id)' has invalid queue '$value'; expected 1 or 2."
    }
    $lane
}

# A task branch is feat/<slug> for feature work or fix/<slug> for a tooling
# hotfix. The claim and delivery gates reject every other prefix, so the
# runner never pushes or merges a branch that is not a queued task's. Returns
# $null when the branch is acceptable, otherwise the message to record.
function Get-TaskBranchError([string]$Branch) {
    if (-not $Branch) { return 'task has no branch' }
    if ($Branch -match '^(feat|fix)/.') { return $null }
    "branch '$Branch' is not a feat/ or fix/ branch"
}

function Get-UtcNow { [DateTime]::UtcNow.ToString('o') }

function Get-LogTimestamp { (Get-Date).ToString('HH:mm:ss') }

# Short stable hash (first 8 hex chars of SHA-256) for logging a text blob such
# as the refill strategy without echoing its content.
function Get-TextShortHash([string]$Text) {
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = $sha.ComputeHash([System.Text.Encoding]::UTF8.GetBytes([string]$Text))
        ([System.BitConverter]::ToString($bytes) -replace '-', '').ToLowerInvariant().Substring(0, 8)
    } finally {
        $sha.Dispose()
    }
}

# Log4j-style line: "<local time> <actor (padded)>: <stage> - <message>".
# Only the actor is padded so the messages line up; long values are not
# truncated, they simply push the message out.
function Format-LogLine([string]$Actor, [string]$Stage, [string]$Message, [string]$Timestamp = '') {
    if (-not $Timestamp) { $Timestamp = Get-LogTimestamp }
    if ($Actor -and $Stage) { return ("{0} {1,-9}: {2} - {3}" -f $Timestamp, $Actor, $Stage, $Message) }
    if ($Actor) { return ("{0} {1} - {2}" -f $Timestamp, $Actor, $Message) }
    ("{0} {1}" -f $Timestamp, $Message)
}

# A wide, unmistakable delimiter around every attempt, so consecutive tasks in
# a lane console or attempt log are easy to tell apart even when an attempt
# only delivers a task that already reached a delivery stage. The detail names
# the mode and stage on begin, and the outcome and elapsed time on end.
function Format-TaskBoundary([string]$Phase, [string]$TaskId, [int]$Attempt, [string]$Detail) {
    $label = 'task {0} attempt {1}' -f $TaskId, $Attempt
    if ($Detail) { $label = '{0} ({1})' -f $label, $Detail }
    '====== {0} {1} ======' -f $Phase, $label
}

function Write-Stamped([string]$Text) { Write-Host (Format-LogLine 'runner' 'lane' $Text) }

function Ensure-QueueDirectory {
    $dir = Split-Path -Parent $QueuePath
    if ($dir -and -not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
}

function Get-LogDirectory { Join-Path (Split-Path -Parent $QueuePath) 'logs' }

function Ensure-LogDirectory {
    $dir = Get-LogDirectory
    if (-not (Test-Path -LiteralPath $dir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
}

# Task ids are slugs, but a log path is derived from the id. Sanitize any
# path separators or other unsafe characters so a malformed id cannot make
# Start-TaskLog write under a nonexistent subdirectory and kill the lane.
function Get-SafeTaskLogId([string]$TaskId) {
    if (-not $TaskId) { return 'task' }
    $safe = ($TaskId -replace '[^A-Za-z0-9_.-]', '-').Trim('-')
    # Win32 drops trailing dots and spaces from a name, so 'task.' would
    # resolve to 'task'. Strip them and keep the collision to the caller's
    # mailbox-id hash suffix.
    $safe = $safe -replace '[. ]+$', ''
    if (-not $safe) { return 'task' }
    # Reserved device names are reserved with or without an extension
    # (CON, CON.txt) and regardless of case; prefix the stem so the file can
    # be created and the case of the original id can still be hashed.
    $stem = ($safe -split '\.')[0]
    if ($stem -match '^(CON|PRN|AUX|NUL|COM[1-9]|LPT[1-9])$') {
        $safe = '_' + $safe
    }
    $safe
}

function Start-TaskLog([string]$TaskId, [int]$Attempt) {
    Ensure-LogDirectory
    $stamp = (Get-Date).ToString('yyyyMMdd-HHmmss')
    $safeId = Get-SafeTaskLogId $TaskId
    $script:LogPath = Join-Path (Get-LogDirectory) ("{0}-attempt{1}-{2}.log" -f $safeId, $Attempt, $stamp)
    # Per-attempt token and cost totals, accumulated from every claude -p
    # invocation this attempt makes and written as one usage-total line.
    $script:UsageTotals = $null
    $line = Format-LogLine 'runner' 'start' ("task {0} attempt {1}" -f $TaskId, $Attempt)
    Add-Content -LiteralPath $script:LogPath -Value $line -Encoding utf8
}

function Write-RunnerLog([string]$Text, [string]$Actor = 'runner', [string]$Stage = 'lane') {
    $line = Format-LogLine $Actor $Stage $Text
    Write-Host $line
    if ($script:LogPath) {
        try { Add-Content -LiteralPath $script:LogPath -Value $line -Encoding utf8 } catch { }
    }
}

function Write-TaskBoundary([string]$Phase, [string]$TaskId, [int]$Attempt, [string]$Detail) {
    Write-RunnerLog (Format-TaskBoundary $Phase $TaskId $Attempt $Detail) 'runner' 'task'
}

# Credentials can reach the queue through a provider error URL or a CI log.
# Keep them out of task records, last_error, and triage output.
function Remove-CredentialText([string]$Text) {
    if (-not $Text) { return '' }
    $value = [string]$Text
    $value = [regex]::Replace($value, '(?i)(?<![\w-])(sk-[A-Za-z0-9_-]{8,})', '<redacted-key>')
    $value = [regex]::Replace($value, '(?i)\b(ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|gho_[A-Za-z0-9]{20,})\b', '<redacted-token>')
    $value = [regex]::Replace($value, '(?i)\b(AKIA[0-9A-Z]{16})\b', '<redacted-token>')
    $value = [regex]::Replace($value, '(?i)([?&;]\s*(?:api[_-]?key|key|token|access_token|auth|sig|signature)=)[^&\s]+', '$1<redacted>')
    $value = [regex]::Replace($value, '(?i)(authorization:\s*bearer\s+)\S+', '$1<redacted>')
    $value = [regex]::Replace($value, '(?i)(x-api-key:\s*)\S+', '$1<redacted>')
    $value = [regex]::Replace($value, '(?i)\b(password|pwd|client_secret|accountkey|sharedaccesskey)\s*=\s*[^;\s]+', '$1=<redacted>')
    $value = [regex]::Replace($value, '(?i)\beyJ[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\.[A-Za-z0-9_-]{10,}\b', '<redacted-jwt>')
    $value = [regex]::Replace($value, '(?i)(https?://)[^/\s:@]+:[^/\s@]+@', '$1<redacted>@')
    $value = [regex]::Replace($value, '(?i)\b(ghs_|ghu_)[A-Za-z0-9]{20,}\b', '<redacted-token>')
    $value
}

function Read-Queue {
    if (-not (Test-Path -LiteralPath $QueuePath)) {
        throw "Queue not found: $QueuePath. Create it with scripts/queue-control.ps1 -AddTask or -ApplyProposal, or plan with scripts/queue-proposer.ps1."
    }
    $queue = Get-Content -Raw -LiteralPath $QueuePath | ConvertFrom-Json
    if ($null -eq $queue.tasks) {
        $queue | Add-Member -NotePropertyName tasks -NotePropertyValue @() -Force
    } elseif ($queue.tasks -isnot [System.Array]) {
        $queue.tasks = @($queue.tasks)
    }
    $queue
}

function Get-TaskDependencyIds($Task, $KnownIds) {
    if (-not $Task.PSObject.Properties['depends_on'] -or -not $Task.depends_on) { return @() }
    @(@($Task.depends_on) | ForEach-Object { [string]$_ } | Where-Object { $KnownIds.ContainsKey($_) })
}

# Returns the ids on one dependency cycle (first id not repeated), or $null.
# Nodes are ids; Dependencies maps an id to the ids that must come before it.
# An id that is not a node is ignored. Iterative DFS so a long queue cannot
# exhaust the call stack.
function Find-DependencyCycle($Nodes, $Dependencies) {
    $nodeSet = @{}
    foreach ($node in @($Nodes)) { $nodeSet[[string]$node] = $true }
    $color = @{}
    foreach ($startNode in @($Nodes)) {
        $start = [string]$startNode
        if ($color.ContainsKey($start) -and $color[$start] -eq 2) { continue }
        $stack = [System.Collections.Generic.List[object]]::new()
        $path = [System.Collections.Generic.List[string]]::new()
        [void]$stack.Add([pscustomobject]@{ Id = $start; Index = 0 })
        $color[$start] = 1
        [void]$path.Add($start)
        while ($stack.Count -gt 0) {
            $frame = $stack[$stack.Count - 1]
            $deps = @()
            if ($Dependencies.ContainsKey($frame.Id)) {
                $deps = @($Dependencies[$frame.Id] | ForEach-Object { [string]$_ } | Where-Object { $nodeSet.ContainsKey($_) })
            }
            if ($frame.Index -lt $deps.Count) {
                $next = $deps[$frame.Index]
                $frame.Index++
                if (-not $color.ContainsKey($next)) {
                    $color[$next] = 1
                    [void]$path.Add($next)
                    [void]$stack.Add([pscustomobject]@{ Id = $next; Index = 0 })
                } elseif ($color[$next] -eq 1) {
                    $cycleStart = $path.IndexOf($next)
                    if ($cycleStart -ge 0) { return @($path[$cycleStart..($path.Count - 1)]) }
                }
            } else {
                $color[$frame.Id] = 2
                [void]$stack.RemoveAt($stack.Count - 1)
                [void]$path.RemoveAt($path.Count - 1)
            }
        }
    }
    $null
}

# Pure queue normalizer: queue object in, task order and finished_at values out,
# no file IO and no mutation. Unfinished tasks are grouped by lane, the lane
# groups are ordered by their cross-lane depends_on edges (lane number as the
# tie-break), and each lane is in stable topological order. Done tasks follow as
# one finished section, oldest derivable finish time first. A dependency cycle
# throws with the cycle ids, so the caller refuses the write.
function Get-NormalizedTaskOrder($queue) {
    $tasks = @($queue.tasks)
    $unfinished = @($tasks | Where-Object { $_.status -ne 'done' })
    $finished = @($tasks | Where-Object { $_.status -eq 'done' })

    $unfinishedById = @{}
    foreach ($task in $unfinished) {
        if ($task.PSObject.Properties['id'] -and $task.id) { $unfinishedById[[string]$task.id] = $task }
    }

    $laneOf = @{}
    $laneTasks = @{}
    foreach ($task in $unfinished) {
        $id = [string]$task.id
        $lane = Get-TaskLane $task
        $laneOf[$id] = $lane
        if (-not $laneTasks.ContainsKey($lane)) { $laneTasks[$lane] = [System.Collections.Generic.List[object]]::new() }
        [void]$laneTasks[$lane].Add($task)
    }

    $allDeps = @{}
    $sameLaneDeps = @{}
    $laneDeps = @{}
    foreach ($task in $unfinished) {
        $id = [string]$task.id
        $taskLane = $laneOf[$id]
        $deps = @(Get-TaskDependencyIds $task $unfinishedById)
        if ($deps.Count -gt 0) { $allDeps[$id] = $deps }
        $localDeps = @($deps | Where-Object { $laneOf[$_] -eq $taskLane })
        if ($localDeps.Count -gt 0) { $sameLaneDeps[$id] = $localDeps }
        foreach ($depId in $deps) {
            $depLane = $laneOf[$depId]
            if ($depLane -eq $taskLane) { continue }
            $taskKey = [string]$taskLane
            $depKey = [string]$depLane
            if (-not $laneDeps.ContainsKey($taskKey)) { $laneDeps[$taskKey] = @() }
            if ($laneDeps[$taskKey] -notcontains $depKey) { $laneDeps[$taskKey] = @($laneDeps[$taskKey]) + $depKey }
        }
    }

    # A genuine dependency cycle among tasks is a queue error, whether the edges
    # stay inside one lane or cross lanes.
    $taskCycle = Find-DependencyCycle @($unfinished | ForEach-Object { [string]$_.id }) $allDeps
    if ($taskCycle) {
        throw ('queue dependency cycle among tasks: {0}' -f (@($taskCycle | Select-Object -Unique) -join ', '))
    }

    # Lane groups: a lane that some unfinished task depends on comes first. When
    # independent chains point both ways between lanes no lane order satisfies
    # every edge; the lane number is the tie-break so the queue still writes
    # (the task graph itself is acyclic).
    $laneNodes = @($laneTasks.Keys | Sort-Object)
    $laneOrder = [System.Collections.Generic.List[int]]::new()
    $remainingLanes = [System.Collections.Generic.List[int]]::new()
    foreach ($lane in $laneNodes) { [void]$remainingLanes.Add([int]$lane) }
    $emittedLanes = @{}
    while ($remainingLanes.Count -gt 0) {
        $picked = $null
        foreach ($lane in $remainingLanes) {
            $ready = $true
            if ($laneDeps.ContainsKey([string]$lane)) {
                foreach ($depLane in $laneDeps[[string]$lane]) {
                    if (-not $emittedLanes.ContainsKey([string]$depLane)) { $ready = $false; break }
                }
            }
            if ($ready) { $picked = $lane; break }
        }
        if ($null -eq $picked) { $picked = $remainingLanes[0] }
        [void]$laneOrder.Add($picked)
        $emittedLanes[[string]$picked] = $true
        [void]$remainingLanes.Remove($picked)
    }

    # Within a lane: stable topological order, dependencies first.
    $orderedUnfinished = [System.Collections.Generic.List[object]]::new()
    foreach ($lane in $laneOrder) {
        $inLane = @($laneTasks[$lane])
        $remaining = [System.Collections.Generic.List[object]]::new()
        foreach ($task in $inLane) { [void]$remaining.Add($task) }
        $emitted = @{}
        while ($remaining.Count -gt 0) {
            $picked = $null
            foreach ($task in $remaining) {
                $ready = $true
                if ($sameLaneDeps.ContainsKey([string]$task.id)) {
                    foreach ($depId in $sameLaneDeps[[string]$task.id]) {
                        if (-not $emitted.ContainsKey([string]$depId)) { $ready = $false; break }
                    }
                }
                if ($ready) { $picked = $task; break }
            }
            if ($null -eq $picked) {
                $cycle = Find-DependencyCycle @($remaining | ForEach-Object { [string]$_.id }) $sameLaneDeps
                $ids = if ($cycle) { @($cycle | Select-Object -Unique) } else { @($remaining | ForEach-Object { [string]$_.id }) }
                throw ('queue dependency cycle among tasks: {0}' -f ($ids -join ', '))
            }
            [void]$orderedUnfinished.Add($picked)
            $emitted[[string]$picked.id] = $true
            [void]$remaining.Remove($picked)
        }
    }

    # Finished section: oldest derivable finish time first, so the task that just
    # finished is appended at the end. A done record with no finished_at migrates
    # from the last progress entry's timestamp; one with no derivable time keeps
    # its relative order at the front of the section.
    $finishedAt = @{}
    $untimed = [System.Collections.Generic.List[object]]::new()
    $timed = [System.Collections.Generic.List[object]]::new()
    $index = 0
    foreach ($task in $finished) {
        $time = $null
        if ($task.PSObject.Properties['finished_at'] -and $task.finished_at) {
            # Keep an existing value verbatim; only sort by its instant.
            try { $time = ConvertTo-UtcDateTime $task.finished_at } catch { $time = $null }
        } else {
            $entries = @(Get-TaskProgress $task)
            if ($entries.Count -gt 0) {
                try {
                    $time = ConvertTo-UtcDateTime $entries[$entries.Count - 1].at
                    $finishedAt[[string]$task.id] = $time.ToString('o')
                } catch { $time = $null }
            }
        }
        if ($null -eq $time) {
            [void]$untimed.Add($task)
        } else {
            [void]$timed.Add([pscustomobject]@{ Task = $task; Time = $time; Index = $index })
        }
        $index++
    }
    $orderedTimed = @($timed | Sort-Object -Property Time, Index | ForEach-Object { $_.Task })
    $orderedFinished = @($untimed) + @($orderedTimed)

    [pscustomobject]@{
        Tasks      = @($orderedUnfinished) + @($orderedFinished)
        FinishedAt = $finishedAt
    }
}

function Save-Queue($queue) {
    # Normalize and validate before touching the file, so a dependency cycle
    # refuses the write and leaves tasks.json unchanged.
    $normalized = Get-NormalizedTaskOrder $queue
    foreach ($task in $normalized.Tasks) {
        $id = if ($task.PSObject.Properties['id']) { [string]$task.id } else { '' }
        if ($id -and $normalized.FinishedAt.ContainsKey($id)) {
            $task | Add-Member -NotePropertyName finished_at -NotePropertyValue $normalized.FinishedAt[$id] -Force
        }
    }
    $queue.tasks = @($normalized.Tasks)
    Ensure-QueueDirectory
    $queue.updated_at = Get-UtcNow
    $json = $queue | ConvertTo-Json -Depth 20
    $temp = "$QueuePath.tmp"
    $utf8 = [System.Text.UTF8Encoding]::new($false)
    # Readers (Read-Queue's Get-Content, the backlog dashboard's Python
    # read_text) open tasks.json without delete sharing, so replacing it fails
    # with access denied while a read is in flight. Retry briefly instead of
    # failing the write; the queue lock still serializes writers.
    $maxAttempts = 20
    for ($attempt = 1; ; $attempt++) {
        try {
            [System.IO.File]::WriteAllText($temp, $json, $utf8)
            [System.IO.File]::Move($temp, $QueuePath, $true)
            break
        } catch {
            $transient = $_.Exception -is [System.IO.IOException] -or
                $_.Exception -is [System.UnauthorizedAccessException] -or
                $_.Exception.InnerException -is [System.IO.IOException] -or
                $_.Exception.InnerException -is [System.UnauthorizedAccessException]
            if (-not $transient -or $attempt -ge $maxAttempts) { throw }
            Start-Sleep -Milliseconds 50
        }
    }
}

function Get-Tasks($queue) { @($queue.tasks) }

function Find-Task($queue, [string]$Id) {
    Get-Tasks $queue | Where-Object { $_.id -eq $Id } | Select-Object -First 1
}

# A grouped task lists the tracking items it closes in its optional `closes`
# array. Entries are tracking item ids of any kind; the architect brief includes
# the full item text for each id and check-tracking requires every listed item
# to be closed before the task is done.
function Get-QueueTaskCloses($Task) {
    if ($null -eq $Task -or -not $Task.PSObject.Properties['closes'] -or $null -eq $Task.closes) { return @() }
    @($Task.closes | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function ConvertTo-QueueTaskCloses($Value, [string]$Context) {
    if ($null -eq $Value) { return @() }
    if ($Value -is [string] -or $Value -isnot [System.Collections.IEnumerable]) {
        throw "$Context closes must be an array of tracking item ids."
    }
    $ids = @()
    foreach ($item in @($Value)) {
        $itemId = ([string]$item).Trim()
        if (-not $itemId) { throw "$Context closes contains an empty tracking item id." }
        if ($itemId -notmatch '^[A-Za-z][A-Za-z0-9-]*$') {
            throw "$Context closes entry '$itemId' is not a tracking item id."
        }
        if ($ids -notcontains $itemId) { $ids += $itemId }
    }
    $ids
}

function Add-QueueTaskRecord($queue, $record, [switch]$AllowSensitiveDeliverable) {
    # Validate and normalize one new task record, then append it. Save-Queue
    # owns ordering, so the caller only needs the lock and a re-read.
    if ($null -eq $record -or $record -is [array]) {
        throw '-AddTask expects one JSON task object, not an array or an empty file.'
    }
    $id = if ($record.PSObject.Properties['id']) { [string]$record.id } else { '' }
    if (-not $id) { throw '-AddTask task record has no id.' }
    if ($id -notmatch '^[A-Za-z0-9][A-Za-z0-9_.-]*$') {
        throw "Task id '$id' must be a slug (letters, digits, '.', '_', '-'); '/' and path separators are not allowed."
    }
    [void](Get-TaskLane $record)
    if ($record.PSObject.Properties['branch'] -and $record.branch) {
        $branchError = Get-TaskBranchError ([string]$record.branch)
        if ($branchError) { throw "-AddTask $branchError." }
    }
    if ($record.PSObject.Properties['closes']) {
        $closes = ConvertTo-QueueTaskCloses $record.closes "-AddTask task '$id'"
        $record | Add-Member -NotePropertyName closes -NotePropertyValue @($closes) -Force
    }
    $sensitive = Get-SensitiveDeliverableReason $record
    if ($sensitive -and -not $AllowSensitiveDeliverable) {
        throw "-AddTask refused: $sensitive. Use scripts/queue-control.ps1 -AllowSensitiveDeliverable only to record an operator-applied task; the lane still cannot run it."
    }
    if (Find-Task $queue $id) {
        throw "Task '$id' already exists; use scripts/queue-control.ps1 -Checkpoint to update it or -Remove first."
    }
    $status = if ($record.PSObject.Properties['status']) { [string]$record.status } else { 'pending' }
    if ($status -ne 'pending') {
        throw "-AddTask adds a pending task (got '$status')."
    }
    foreach ($default in @(
            @('status', 'pending'), @('stage', 'new'), @('pr', $null),
            @('attempts', 0), @('claimed_at', $null),
            @('claimed_by_pid', $null), @('last_error', $null))) {
        $name = [string]$default[0]
        if (-not $record.PSObject.Properties[$name]) {
            $record | Add-Member -NotePropertyName $name -NotePropertyValue $default[1]
        }
    }
    $record.status = 'pending'
    $record.attempts = 0
    $record.claimed_at = $null
    $record.claimed_by_pid = $null
    $record.last_error = $null
    $record.pr = $null
    $queue.tasks = @(Get-Tasks $queue) + $record
    $record
}

function Get-TaskTouches($Task) {
    if (-not $Task.PSObject.Properties['touches'] -or $null -eq $Task.touches) { return @() }
    @($Task.touches | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function Test-PathPrefixOverlap([string]$Left, [string]$Right) {
    $leftPath = $Left.Replace('\', '/').TrimEnd('/')
    $rightPath = $Right.Replace('\', '/').TrimEnd('/')
    if (-not $leftPath -or -not $rightPath) { return $false }
    if ($leftPath -eq $rightPath) { return $true }
    ($leftPath.StartsWith($rightPath + '/', [StringComparison]::OrdinalIgnoreCase) -or
        $rightPath.StartsWith($leftPath + '/', [StringComparison]::OrdinalIgnoreCase))
}

function Test-TouchesDisjoint($Left, $Right) {
    foreach ($leftPath in @($Left)) {
        foreach ($rightPath in @($Right)) {
            if (Test-PathPrefixOverlap $leftPath $rightPath) { return $false }
        }
    }
    $true
}

function Test-TaskRunnable($queue, $Task) {
    if ($Task.status -ne 'pending') { return $false }
    if ($Task.PSObject.Properties['depends_on'] -and $Task.depends_on) {
        foreach ($dependency in @($Task.depends_on)) {
            $depTask = Find-Task $queue ([string]$dependency)
            if (-not $depTask -or $depTask.status -ne 'done') { return $false }
        }
    }
    $true
}

function Get-MaxAttempts($queue) {
    if ($queue.PSObject.Properties['max_attempts'] -and $queue.max_attempts) { [int]$queue.max_attempts } else { 3 }
}

function Get-TaskTimeout($queue) {
    if ($queue.PSObject.Properties['task_timeout_minutes'] -and $queue.task_timeout_minutes) { return [int]$queue.task_timeout_minutes }
    return 150
}

function Get-StageTimeout($queue) {
    if ($queue.PSObject.Properties['stage_timeout_minutes'] -and $queue.stage_timeout_minutes) { return [int]$queue.stage_timeout_minutes }
    return 60
}

function Get-CheckWaitMinutes($queue) {
    if ($queue.PSObject.Properties['check_wait_minutes'] -and [int]$queue.check_wait_minutes -gt 0) {
        return [int]$queue.check_wait_minutes
    }
    return 15
}

function Get-ConflictRepairAttempts($queue) {
    if ($queue.PSObject.Properties['conflict_repair_attempts'] -and $null -ne $queue.conflict_repair_attempts) {
        return [Math]::Max(0, [int]$queue.conflict_repair_attempts)
    }
    return 3
}

function Get-LeaseMinutes($queue) {
    if ($queue.PSObject.Properties['lease_minutes'] -and $queue.lease_minutes) { [int]$queue.lease_minutes } else { 180 }
}

function ConvertTo-UtcDateTime($value) {
    if ($value -is [DateTime]) { return $value.ToUniversalTime() }
    if ($value -is [DateTimeOffset]) { return $value.UtcDateTime }
    [DateTimeOffset]::Parse([string]$value, [System.Globalization.CultureInfo]::InvariantCulture).UtcDateTime
}

function Get-ClaudePath {
    $cmd = Get-Command claude -ErrorAction SilentlyContinue
    if (-not $cmd) { throw 'claude was not found on PATH. Pass -ClaudePath.' }
    $cmd.Source
}

function Enter-QueueLock([int]$TimeoutSeconds = 30) {
    Ensure-QueueDirectory
    $lockPath = "$QueuePath.lock"
    $deadline = [DateTime]::UtcNow.AddSeconds($TimeoutSeconds)
    do {
        try {
            return [System.IO.File]::Open(
                $lockPath,
                [System.IO.FileMode]::OpenOrCreate,
                [System.IO.FileAccess]::ReadWrite,
                [System.IO.FileShare]::None)
        } catch [System.IO.IOException] {
            Start-Sleep -Milliseconds 200
        }
    } while ([DateTime]::UtcNow -lt $deadline)
    throw "Another queue runner holds $lockPath."
}

function Get-TaskAttemptLogPath([string]$TaskId) {
    if (-not $TaskId) { return '' }
    try {
        $dir = Get-LogDirectory
        if (-not (Test-Path -LiteralPath $dir)) { return '' }
        $safeId = Get-SafeTaskLogId $TaskId
        $log = Get-ChildItem -LiteralPath $dir -Filter ("{0}-attempt*.log" -f $safeId) -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime | Select-Object -Last 1
        if ($log) { return $log.FullName }
    } catch { }
    ''
}

function Get-TriageLogPath([string]$TaskId) {
    $attempt = Get-TaskAttemptLogPath $TaskId
    if ($attempt) { return $attempt }
    if (-not $TaskId) { return '' }
    Join-Path (Get-LogDirectory) ("{0}-triage.log" -f (Get-SafeTaskLogId $TaskId))
}

# Mailbox folder ids stay unique after sanitizing. A changed id keeps the
# sanitized slug and adds an 8-hex SHA-256 suffix of the original id.
function Get-TaskMailboxId([string]$TaskId) {
    if (-not $TaskId) { return '' }
    if ($TaskId -match '^\.+$') { return '' }
    $safeId = Get-SafeTaskLogId $TaskId
    if (-not $safeId -or $safeId -match '^\.+$') { return '' }
    if ($safeId -ceq $TaskId) { return $safeId }
    $hasher = [System.Security.Cryptography.SHA256]::Create()
    try {
        $hash = $hasher.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($TaskId))
    } finally {
        $hasher.Dispose()
    }
    $suffix = ([System.BitConverter]::ToString($hash) -replace '-', '').Substring(0, 8).ToLowerInvariant()
    '{0}-{1}' -f $safeId, $suffix
}

# Per-task mailbox folder: <queue dir>/tasks/<mailbox id>/msgs. The runner
# creates it at claim and removes the per-task folder at done. The returned
# path is absolute so a worktree subagent can open it.
function Get-TaskMailboxDirectory([string]$TaskId, [string]$QueueFile = '') {
    if (-not $TaskId) { return '' }
    if (-not $QueueFile) { $QueueFile = $QueuePath }
    if (-not $QueueFile) { return '' }
    $mailboxId = Get-TaskMailboxId $TaskId
    # Reject any all-dots id ('.', '..', '...'): Win32 strips trailing dots,
    # so an all-dots id resolves to the queue directory and callers remove
    # tasks/<mailbox id> recursively, deleting queue state.
    if (-not $mailboxId) { return '' }
    $dir = Join-Path (Split-Path -Parent $QueueFile) ('tasks\{0}\msgs' -f $mailboxId)
    [System.IO.Path]::GetFullPath($dir)
}

# Create the mailbox folder. Existing messages stay in place so a retry or
# resume keeps the prior exchange. Pass -Fresh on the first claim of a new
# task to drop leftovers from a failed cleanup of a reused id.
function Initialize-TaskMailbox([string]$TaskId, [string]$QueueFile = '', [switch]$Fresh) {
    $dir = Get-TaskMailboxDirectory $TaskId $QueueFile
    if (-not $dir) { return '' }
    if ($Fresh) {
        $taskDir = Split-Path -Parent $dir
        if (Test-Path -LiteralPath $taskDir) {
            Remove-Item -LiteralPath $taskDir -Recurse -Force
        }
    }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $dir
}

# Claim-time mailbox init. A task record without mailbox_initialized starts
# fresh so leftovers from a failed cleanup of a reused id cannot leak into a
# new task; a retry, resume, or unblock keeps the existing exchange.
function Initialize-TaskMailboxForClaim($Task, [string]$QueueFile = '') {
    if ($null -eq $Task) { return '' }
    $taskId = if ($Task.PSObject.Properties['id']) { [string]$Task.id } else { '' }
    if (-not $taskId) { return '' }
    $initialized = $false
    if ($Task.PSObject.Properties['mailbox_initialized'] -and $Task.mailbox_initialized) {
        $initialized = $true
    }
    if ($initialized) {
        return (Initialize-TaskMailbox $taskId $QueueFile)
    }
    Initialize-TaskMailbox $taskId $QueueFile -Fresh
}

function Get-TaskMailboxMessageTypes {
    @('spec-defect', 'revision', 'finding', 'fix', 'decision')
}

function ConvertTo-TaskMailboxToken([string]$Value) {
    if (-not $Value) { return '' }
    ($Value -replace '[^A-Za-z0-9_.-]', '-').Trim('-')
}

# Write one immutable mailbox file. The name is NNNN-<from>-<type>.md and is
# never reused or overwritten.
function Write-TaskMailboxMessage {
    param(
        [Parameter(Mandatory = $true)][string]$TaskId,
        [Parameter(Mandatory = $true)][string]$From,
        [Parameter(Mandatory = $true)][string]$To,
        [Parameter(Mandatory = $true)][string]$Type,
        [string]$Refs = '',
        [string]$Body = '',
        [string]$Severity = '',
        [string]$Size = '',
        [string]$Attempt = '',
        [string]$Round = '',
        [string]$InReplyTo = '',
        [string]$QueueFile = ''
    )

    $dir = Initialize-TaskMailbox $TaskId $QueueFile
    if (-not $dir) { throw "mailbox id is empty or unsafe: $TaskId" }
    $fromToken = ConvertTo-TaskMailboxToken $From
    $typeToken = ConvertTo-TaskMailboxToken $Type
    if (-not $fromToken -or -not $typeToken) { throw 'mailbox from and type are required' }
    if ((Get-TaskMailboxMessageTypes) -notcontains $Type) { throw "unknown mailbox type: $Type" }
    if (-not $To) { throw 'mailbox to is required' }
    if ($Type -eq 'finding') {
        if (@('low', 'medium', 'high', 'critical') -cnotcontains $Severity) {
            throw 'finding messages require severity low|medium|high|critical'
        }
        if (@('trivial', 'small', 'normal') -cnotcontains $Size) { throw 'finding messages require size trivial|small|normal' }
    }

    $next = 1
    $existing = @(Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue)
    foreach ($file in $existing) {
        if ($file.Name -match '^(\d{4})-') {
            $n = [int]$Matches[1]
            if ($n -ge $next) { $next = $n + 1 }
        }
    }
    if ($next -gt 9999) { throw 'mailbox message sequence exhausted' }

    $name = '{0:D4}-{1}-{2}.md' -f $next, $fromToken, $typeToken
    $path = Join-Path $dir $name
    $full = [System.IO.Path]::GetFullPath($path)
    $root = [System.IO.Path]::GetFullPath($dir)
    $prefix = $root.TrimEnd('\', '/') + [System.IO.Path]::DirectorySeparatorChar
    if (-not $full.StartsWith($prefix, [System.StringComparison]::OrdinalIgnoreCase)) {
        throw 'mailbox write escaped the task folder'
    }
    if (Test-Path -LiteralPath $full) { throw "mailbox file already exists: $name" }

    $lines = @(
        ('from: {0}' -f $From)
        ('to: {0}' -f $To)
        ('type: {0}' -f $Type)
        ('refs: {0}' -f $Refs)
    )
    if ($Attempt) { $lines += ('attempt: {0}' -f $Attempt) }
    if ($Round) { $lines += ('round: {0}' -f $Round) }
    if ($InReplyTo) { $lines += ('in_reply_to: {0}' -f $InReplyTo) }
    if ($Severity) { $lines += ('severity: {0}' -f $Severity) }
    if ($Size) { $lines += ('size: {0}' -f $Size) }
    $text = (($lines + @('', $Body)) -join "`n")
    $bytes = [System.Text.UTF8Encoding]::new($false).GetBytes($text)
    $stream = [System.IO.File]::Open($full, [System.IO.FileMode]::CreateNew, [System.IO.FileAccess]::Write, [System.IO.FileShare]::None)
    try {
        $stream.Write($bytes, 0, $bytes.Length)
    } finally {
        $stream.Dispose()
    }
    $full
}

function ConvertFrom-TaskMailboxMessage([string]$Path) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path)) { return $null }
    $raw = [System.IO.File]::ReadAllText($Path)
    $raw = $raw -replace "`r`n", "`n"
    $parts = $raw -split "`n`n", 2
    $header = $parts[0]
    $body = if ($parts.Count -gt 1) { $parts[1] } else { '' }
    $fields = @{
        from = ''; to = ''; type = ''; refs = ''; severity = ''; size = ''
        attempt = ''; round = ''; in_reply_to = ''; body = $body; path = $Path
    }
    foreach ($line in ($header -split "`n")) {
        if ($line -match '^(from|to|type|refs|severity|size|attempt|round|in_reply_to):\s*(.*)$') {
            $fields[$Matches[1]] = $Matches[2]
        }
    }
    [pscustomobject]$fields
}

# Persist reviewer findings from structured ```mailbox fences. The reviewer
# stays read-only; this helper is the write path.
function Save-ReviewerMailboxFindings {
    param(
        [Parameter(Mandatory = $true)][string]$TaskId,
        [Parameter(Mandatory = $true)][string]$Report,
        [string]$QueueFile = ''
    )

    if (-not (Get-TaskMailboxDirectory $TaskId $QueueFile)) {
        throw "mailbox id is empty or unsafe: $TaskId"
    }
    $written = New-Object System.Collections.Generic.List[string]
    $reportText = if ($Report) { $Report -replace "`r`n", "`n" } else { '' }
    $opens = [regex]::Matches($reportText, '```mailbox\b')
    $pattern = '(?s)```mailbox\s*\n(.*?)```'
    $found = [regex]::Matches($reportText, $pattern)
    if ($opens.Count -ne $found.Count) { throw 'reviewer mailbox block is unclosed' }
    if ($found.Count -eq 0) { return @() }
    $existing = @{}
    $dir = Get-TaskMailboxDirectory $TaskId $QueueFile
    if ($dir -and (Test-Path -LiteralPath $dir)) {
        foreach ($file in @(Get-ChildItem -LiteralPath $dir -File -ErrorAction SilentlyContinue)) {
            $parsedExisting = ConvertFrom-TaskMailboxMessage $file.FullName
            if ($parsedExisting -and $parsedExisting.type -eq 'finding') {
                $existing[(Get-TaskMailboxFindingFingerprint $parsedExisting)] = $file.FullName
            }
        }
    }
    foreach ($match in $found) {
        $block = $match.Groups[1].Value -replace "`r`n", "`n"
        $parsed = ConvertFrom-TaskMailboxText $block
        if ($parsed.type -ne 'finding') { throw 'reviewer mailbox block must have type finding' }
        if ($parsed.from -and $parsed.from -ne 'task-reviewer' -and $parsed.from -ne 'second-family-reviewer') {
            throw 'reviewer mailbox block from must be task-reviewer or second-family-reviewer'
        }
        $from = if ($parsed.from) { $parsed.from } else { 'task-reviewer' }
        $to = if ($parsed.to) { $parsed.to } else { 'task-architect' }
        $normalized = [pscustomobject]@{
            from = $from
            refs = [string]$parsed.refs
            severity = [string]$parsed.severity
            size = [string]$parsed.size
            body = [string]$parsed.body
        }
        $fingerprint = Get-TaskMailboxFindingFingerprint $normalized
        if ($existing.ContainsKey($fingerprint)) {
            $written.Add([string]$existing[$fingerprint])
            continue
        }
        $path = Write-TaskMailboxMessage -TaskId $TaskId -From $from -To $to -Type 'finding' -Refs $parsed.refs -Body $parsed.body -Severity $parsed.severity -Size $parsed.size -Attempt $parsed.attempt -Round $parsed.round -InReplyTo $parsed.in_reply_to -QueueFile $QueueFile
        $existing[$fingerprint] = $path
        $written.Add($path)
    }
    @($written)
}

function Get-TaskMailboxFindingFingerprint($Message) {
    $from = if ($Message.from) { [string]$Message.from } else { 'task-reviewer' }
    $text = '{0}|{1}|{2}|{3}|{4}' -f $from, [string]$Message.refs, [string]$Message.severity, [string]$Message.size, [string]$Message.body
    $hasher = [System.Security.Cryptography.SHA256]::Create()
    try {
        $hash = $hasher.ComputeHash([System.Text.Encoding]::UTF8.GetBytes($text))
    } finally {
        $hasher.Dispose()
    }
    ([System.BitConverter]::ToString($hash) -replace '-', '').ToLowerInvariant()
}

function Get-ReviewerMailboxPersistReceiptPath([string]$TaskId, [string]$QueueFile = '', [string]$AgentType = '', [string]$AgentId = '') {
    $dir = Get-TaskMailboxDirectory $TaskId $QueueFile
    if (-not $dir) { return '' }
    $typeToken = ConvertTo-TaskMailboxToken $AgentType
    $idToken = ConvertTo-TaskMailboxToken $AgentId
    if ($typeToken -and $idToken) {
        return (Join-Path $dir ('review-persist-{0}-{1}.json' -f $typeToken, $idToken))
    }
    if ($typeToken) {
        return (Join-Path $dir ('review-persist-{0}.json' -f $typeToken))
    }
    Join-Path $dir 'review-persist.json'
}

function Write-ReviewerMailboxPersistReceipt {
    param(
        [Parameter(Mandatory = $true)][string]$TaskId,
        [Parameter(Mandatory = $true)][string]$QueueFile,
        [Parameter(Mandatory = $true)][string]$Status,
        [string]$AgentId = '',
        [string]$AgentType = '',
        [int]$FindingCount = 0,
        [string]$Detail = ''
    )
    $dir = Get-TaskMailboxDirectory $TaskId $QueueFile
    if (-not $dir) { throw "mailbox id is empty or unsafe: $TaskId" }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $payload = [ordered]@{
        status = $Status
        agent_id = $AgentId
        agent_type = $AgentType
        finding_count = $FindingCount
        detail = $Detail
        written_at = [DateTime]::UtcNow.ToString('o')
    }
    $json = ($payload | ConvertTo-Json -Compress)
    $paths = New-Object System.Collections.Generic.List[string]
    if ($AgentType) {
        $paths.Add((Get-ReviewerMailboxPersistReceiptPath $TaskId $QueueFile $AgentType ''))
    }
    if ($AgentType -and $AgentId) {
        $paths.Add((Get-ReviewerMailboxPersistReceiptPath $TaskId $QueueFile $AgentType $AgentId))
    }
    if ($paths.Count -eq 0) {
        $paths.Add((Get-ReviewerMailboxPersistReceiptPath $TaskId $QueueFile))
    }
    foreach ($path in $paths) {
        [System.IO.File]::WriteAllText($path, $json)
    }
    $paths[0]
}

function Read-ReviewerMailboxPersistReceipt([string]$TaskId, [string]$QueueFile = '', [string]$AgentType = '', [string]$AgentId = '') {
    $path = Get-ReviewerMailboxPersistReceiptPath $TaskId $QueueFile $AgentType $AgentId
    if (-not $path -or -not (Test-Path -LiteralPath $path)) { return $null }
    Get-Content -LiteralPath $path -Raw | ConvertFrom-Json
}

function Get-SubagentTranscriptAssistantTexts([string]$TranscriptPath) {
    if (-not $TranscriptPath -or -not (Test-Path -LiteralPath $TranscriptPath)) {
        throw "subagent transcript is missing: $TranscriptPath"
    }
    $lines = [System.IO.File]::ReadAllLines($TranscriptPath)
    $messages = New-Object System.Collections.Generic.List[object]
    foreach ($line in $lines) {
        if (-not $line.Trim()) { continue }
        try { $row = $line | ConvertFrom-Json } catch { continue }
        $role = ''
        $rowType = ''
        $isMeta = $false
        if ($row.PSObject.Properties['type']) { $rowType = [string]$row.type; $role = $rowType }
        if (-not $role -and $row.PSObject.Properties['role']) { $role = [string]$row.role }
        if ($row.PSObject.Properties['message'] -and $row.message -and $row.message.PSObject.Properties['role']) {
            $role = [string]$row.message.role
        }
        if ($row.PSObject.Properties['isMeta'] -and $row.isMeta) { $isMeta = $true }
        if ($row.PSObject.Properties['message'] -and $row.message -and $row.message.PSObject.Properties['isMeta'] -and $row.message.isMeta) { $isMeta = $true }
        $text = ''
        $content = $null
        $toolResult = $false
        if ($row.PSObject.Properties['message'] -and $row.message) { $content = $row.message.content }
        elseif ($row.PSObject.Properties['content']) { $content = $row.content }
        if ($content -is [string]) { $text = $content }
        elseif ($content) {
            $parts = @()
            foreach ($part in @($content)) {
                if ($part -is [string]) { $parts += $part; continue }
                if ($part.PSObject.Properties['type'] -and [string]$part.type -eq 'tool_result') {
                    $toolResult = $true
                    continue
                }
                if ($part.PSObject.Properties['type'] -and [string]$part.type -eq 'tool_use') { continue }
                if ($part.PSObject.Properties['text']) { $parts += [string]$part.text }
            }
            $text = ($parts -join "`n")
        }
        if ($row.PSObject.Properties['type'] -and [string]$row.type -eq 'tool_result') { $toolResult = $true }
        $messages.Add([pscustomobject]@{ Role = $role; Text = $text; ToolResult = $toolResult; IsMeta = $isMeta; RowType = $rowType })
    }
    $lastUser = -1
    for ($i = 0; $i -lt $messages.Count; $i++) {
        # Claude Code stores tool results as user-role tool_result rows and
        # injects isMeta or system rows. A new review round starts only at a
        # real prompt or resume message.
        if ($messages[$i].Role -ne 'user') { continue }
        if ($messages[$i].ToolResult -or $messages[$i].IsMeta) { continue }
        if ($messages[$i].RowType -and $messages[$i].RowType -ne 'user') { continue }
        if (-not $messages[$i].Text) { continue }
        $lastUser = $i
    }
    $texts = @()
    for ($i = $lastUser + 1; $i -lt $messages.Count; $i++) {
        if ($messages[$i].Role -eq 'assistant' -and $messages[$i].Text) {
            $texts += [string]$messages[$i].Text
        }
    }
    @($texts)
}

function ConvertFrom-ReviewerSummary([string]$Summary) {
    if (-not $Summary -or -not $Summary.Trim()) { throw 'reviewer summary is missing' }
    $text = $Summary -replace "`r`n", "`n"
    if ($text -match '```mailbox') { throw 'reviewer summary must not contain mailbox blocks' }
    $status = ''
    $count = $null
    $security = ''
    $outcome = ''
    foreach ($line in ($text -split "`n")) {
        if ($line -match '^\s*status:\s*(clean|findings)\s*$') { $status = $Matches[1] }
        elseif ($line -match '^\s*count:\s*(\d+)\s*$') { $count = [int]$Matches[1] }
        elseif ($line -match '^\s*security:\s*(.+?)\s*$') { $security = $Matches[1].Trim() }
        elseif ($line -match '^\s*outcome:\s*(.+?)\s*$') { $outcome = $Matches[1].Trim() }
    }
    if ($status -ne 'clean' -and $status -ne 'findings') { throw 'reviewer summary requires status: clean or status: findings' }
    if ($null -eq $count) { throw 'reviewer summary requires count' }
    if (-not $security) { throw 'reviewer summary requires security: none or security: <severity> <file:line>' }
    if ($security -ne 'none' -and $security -notmatch '^(low|medium|high|critical)\b') {
        throw 'reviewer summary security must be none or security: <severity> <file:line>'
    }
    if (-not $outcome) { throw 'reviewer summary requires outcome' }
    if ($status -eq 'clean' -and $count -ne 0) { throw 'clean review summary requires count 0' }
    if ($status -eq 'findings' -and $count -lt 1) { throw 'findings review summary requires count of at least 1' }
    [pscustomobject]@{ status = $status; count = $count; security = $security; outcome = $outcome }
}

function Get-ReviewerSummaryCount([string]$Summary) {
    $parsed = ConvertFrom-ReviewerSummary $Summary
    [int]$parsed.count
}

function ConvertFrom-TaskMailboxText([string]$Text) {
    $raw = if ($Text) { $Text -replace "`r`n", "`n" } else { '' }
    $parts = $raw -split "`n`n", 2
    $header = $parts[0]
    $body = if ($parts.Count -gt 1) { $parts[1].Trim() } else { '' }
    $fields = @{
        from = ''; to = ''; type = ''; refs = ''; severity = ''; size = ''
        attempt = ''; round = ''; in_reply_to = ''; body = $body
    }
    foreach ($line in ($header -split "`n")) {
        if ($line -match '^(from|to|type|refs|severity|size|attempt|round|in_reply_to):\s*(.*)$') {
            $fields[$Matches[1]] = $Matches[2].Trim()
        }
    }
    [pscustomobject]$fields
}

function Clear-TaskMailbox([string]$TaskId, [string]$QueueFile = '') {
    $dir = Get-TaskMailboxDirectory $TaskId $QueueFile
    if (-not $dir) { return }
    $taskDir = Split-Path -Parent $dir
    if (Test-Path -LiteralPath $taskDir) {
        Remove-Item -LiteralPath $taskDir -Recurse -Force
    }
}

function Get-RepoHeadAndStatus([string]$RepoRoot) {
    $headOutput = @(& git -C $RepoRoot rev-parse HEAD 2>$null)
    if ($LASTEXITCODE -ne 0) { return $null }
    $tip = @($headOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($tip)) { return $null }
    $statusOutput = @(& git -C $RepoRoot status --porcelain --untracked-files=no 2>$null)
    if ($LASTEXITCODE -ne 0) { return $null }
    $statusText = (@($statusOutput | ForEach-Object { [string]$_ }) -join "`n")
    $statusText = ($statusText -replace "`r`n", "`n").TrimEnd("`n")
    return [pscustomobject]@{ Tip = $tip; Status = $statusText }
}
