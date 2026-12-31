
function Get-ArchitectBlockReason($Task) {
    if (-not $Task -or -not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return '' }
    $entries = @($Task.progress)
    if ($entries.Count -eq 0) { return '' }
    $last = $entries[$entries.Count - 1]
    if ([string]$last.event -eq 'architect-blocked') { return [string]$last.detail }
    ''
}

# The architect's checkpoint detail opens with 'needs human input:', so
# prefixing it again produced 'architect needs human input: needs human input:'.
function Format-ArchitectBlockReason([string]$Detail) {
    $question = ([string]$Detail).Trim()
    if ($question -match '^needs human input:\s*') { return ('architect {0}' -f $question) }
    'architect needs human input: {0}' -f $question
}

# A blocked task is still scheduler-blocked, but the display should distinguish
# recovery-in-progress from a block that needs the operator. The persisted
# `status` stays `blocked`; only the display string changes.
function Get-TaskDisplayState($Task) {
    $status = [string]$Task.status
    if ($status -ne 'blocked') { return $status }
    $lastError = [string]$Task.last_error
    if ($lastError -match '^operator block:' -or
        $lastError -match '^triage (escalate|skip|defer)' -or
        $lastError -match '^triage retry (budget exhausted|refused)' -or
        $lastError -match 'architect needs human input') {
        return 'blocked (operator)'
    }
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        $entries = @($Task.progress)
        for ($i = $entries.Count - 1; $i -ge 0; $i--) {
            $entry = $entries[$i]
            if ([string]$entry.event -eq 'triage') {
                if ([string]$entry.detail -match '^triage (escalate|skip|defer)' -or
                    [string]$entry.detail -match '^triage retry (budget exhausted|refused)') { return 'blocked (operator)' }
                break
            }
            if ([string]$entry.event -eq 'triage-invalid') { break }
        }
    }
    'blocked (triaging)'
}

function Get-TaskStatusColor($Task) {
    switch (Get-TaskDisplayState $Task) {
        'blocked (operator)' { return 'Red' }
        'blocked (triaging)' { return 'Yellow' }
        'claimed' { return 'Green' }
        default {
            if ([string]$Task.status -ne 'done' -and $Task.last_error) { return 'Yellow' }
            return $null
        }
    }
}

function Get-ReviewFixActor([string]$Detail) {
    if ($Detail -match '(?i)\b(task-coder|odbc-coder|coder)\b') { return 'coder' }
    if ($Detail -match '(?i)\barchitect\b') { return 'architect' }
    'architect'
}

function Get-EventLogFields([string]$Event, $Task = $null, [string]$Detail = '') {
    switch ($Event) {
        'claimed' {
            $status = if ($Task -and [string]$Task.stage -in @('reviewed', 'pr_open')) { 'start' } else { 'claim' }
            return [pscustomobject]@{ Actor = 'runner'; Stage = $status }
        }
        'tester-start' { return [pscustomobject]@{ Actor = 'tester'; Stage = 'start' } }
        { $_ -in @('fixture-committed', 'fixture_committed') } { return [pscustomobject]@{ Actor = 'tester'; Stage = 'done' } }
        'coder-start' { return [pscustomobject]@{ Actor = 'coder'; Stage = 'start' } }
        { $_ -in @('sdk-implemented', 'mock-implemented', 'sample-rust', 'sample-csharp', 'sample-java') } { return [pscustomobject]@{ Actor = 'coder'; Stage = 'step' } }
        'gate-start' { return [pscustomobject]@{ Actor = 'coder'; Stage = 'gate' } }
        'gate-done' { return [pscustomobject]@{ Actor = 'coder'; Stage = 'done' } }
        'reviewer-start' { return [pscustomobject]@{ Actor = 'reviewer'; Stage = 'start' } }
        'reviewer-done' { return [pscustomobject]@{ Actor = 'reviewer'; Stage = 'done' } }
        'review-fix-start' { return [pscustomobject]@{ Actor = (Get-ReviewFixActor $Detail); Stage = 'fix' } }
        'review-fix-done' { return [pscustomobject]@{ Actor = (Get-ReviewFixActor $Detail); Stage = 'done' } }
        'implemented' { return [pscustomobject]@{ Actor = 'coder'; Stage = 'done' } }
        'reviewed' { return [pscustomobject]@{ Actor = 'architect'; Stage = 'done' } }
        'pr-submitted' { return [pscustomobject]@{ Actor = 'architect'; Stage = 'pr' } }
        { $_ -in @('checks-failed', 'checks-passed', 'codeql-dismissed') } { return [pscustomobject]@{ Actor = 'runner'; Stage = 'checks' } }
        'merged' { return [pscustomobject]@{ Actor = 'architect'; Stage = 'merged' } }
        'done' { return [pscustomobject]@{ Actor = 'runner'; Stage = 'done' } }
        { $_ -in @('blocked', 'delivery-blocked-identical') } { return [pscustomobject]@{ Actor = 'runner'; Stage = 'blocked' } }
        'triage' { return [pscustomobject]@{ Actor = 'triage'; Stage = 'triage' } }
        'triage-invalid' { return [pscustomobject]@{ Actor = 'triage'; Stage = 'triage' } }
        'repair-no-fix' { return [pscustomobject]@{ Actor = 'runner'; Stage = 'blocked' } }
        'sub-item-excluded' { return [pscustomobject]@{ Actor = 'operator'; Stage = 'ready' } }
        'triage-fix' { return [pscustomobject]@{ Actor = 'triage'; Stage = 'fix' } }
        'triage-fix-abandoned' { return [pscustomobject]@{ Actor = 'triage'; Stage = 'abandon' } }
        'triage-abandoned' { return [pscustomobject]@{ Actor = 'triage'; Stage = 'abandon' } }
        'architect-repair' { return [pscustomobject]@{ Actor = 'architect'; Stage = 'repair' } }
        'operator-fixed' { return [pscustomobject]@{ Actor = 'operator'; Stage = 'ready' } }
        'architect-blocked' { return [pscustomobject]@{ Actor = 'architect'; Stage = 'blocked' } }
        { $_ -in @('tooling-fix-queued', 'tooling-fix-merged') } { return [pscustomobject]@{ Actor = 'runner'; Stage = 'tooling' } }
        { $_ -in @('pr-conflict', 'pr-conflict-unverified', 'pr-repair', 'pr-followup', 'pr-link', 'branch-updated', 'tip-replayed') } { return [pscustomobject]@{ Actor = 'runner'; Stage = 'pr' } }
        'rebalanced' { return [pscustomobject]@{ Actor = 'runner'; Stage = 'lane' } }
        default { return [pscustomobject]@{ Actor = 'runner'; Stage = $Event } }
    }
}

function Add-TaskProgressEvent($Task, [string]$Event, [string]$Detail, [hashtable]$Extra) {
    # Optional fields (fingerprint, tip, kind, diagnosis, ...) stay on the
    # event so a later runner can reason about the same failure without
    # re-fetching CI. Every existing caller passes only three arguments.
    $entry = [ordered]@{
        at     = Get-UtcNow
        event  = $Event
        detail = (Remove-CredentialText $Detail)
    }
    if ($Extra) {
        foreach ($key in $Extra.Keys) {
            $value = $Extra[$key]
            if ($value -is [string]) { $value = Remove-CredentialText $value }
            if ($key -and $null -ne $value) { $entry[$key] = $value }
        }
    }
    $record = [pscustomobject]$entry
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        $Task.progress = @($Task.progress) + $record
    } else {
        $Task | Add-Member -NotePropertyName progress -NotePropertyValue @($record) -Force
    }
}

function Set-TaskCheckpoint($Task, [string]$Now, [string]$Event, [string]$Detail, [string]$Stage, [string]$Notes, [bool]$SetNotes, [hashtable]$Extra = $null) {
    if ($Event) { Add-TaskProgressEvent $Task $Event $Detail $Extra }
    if ($Stage) { $Task.stage = $Stage }
    if ($SetNotes) {
        $Task | Add-Member -NotePropertyName notes -NotePropertyValue $Notes -Force
    }
    $Task | Add-Member -NotePropertyName claimed_at -NotePropertyValue $Now -Force
}

# An operator block and an operator done are explicit queue writes. The
# transitions are pure and lock-free; the caller holds the queue lock, finds
# the task, and saves the queue. An `operator block:` last_error marks the
# block so triage never retries it; only -Unblock clears it.
function Set-TaskBlocked($Task, [string]$Reason) {
    if ([string]::IsNullOrWhiteSpace($Reason)) {
        throw '-Block needs a non-empty -Reason.'
    }
    if ($Task.status -eq 'done') {
        throw "Task '$($Task.id)' is done and cannot be blocked."
    }
    if ($Task.status -eq 'claimed') {
        throw "Task '$($Task.id)' is claimed (attempt $($Task.attempts)); wait for the runner to release it before blocking it."
    }
    $Task.status = 'blocked'
    $Task | Add-Member -NotePropertyName last_error -NotePropertyValue ("operator block: {0}" -f $Reason) -Force
    $Task | Add-Member -NotePropertyName claimed_at -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName claimed_by_pid -NotePropertyValue $null -Force
    Add-TaskProgressEvent $Task 'blocked' ("operator: {0}" -f $Reason)
}

function Set-TaskDone($Task, [string]$Now) {
    if ($Task.status -eq 'done') {
        throw "Task '$($Task.id)' is already done."
    }
    if ($Task.status -eq 'claimed') {
        throw "Task '$($Task.id)' is claimed (attempt $($Task.attempts)); wait for the runner to release it before marking it done."
    }
    $Task.status = 'done'
    $Task.stage = 'merged'
    $Task | Add-Member -NotePropertyName last_error -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName claimed_at -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName claimed_by_pid -NotePropertyValue $null -Force
    $Task | Add-Member -NotePropertyName finished_at -NotePropertyValue $Now -Force
    Clear-FailureFields $Task
    Add-TaskProgressEvent $Task 'done' 'marked done by operator'
}

# A success or a fix invalidates the previous failure identity; leaving it
# would make the next distinct failure look "already repaired".
function Clear-FailureFields($Task) {
    foreach ($name in @('failure_signature', 'failure_tip', 'failure_kind')) {
        if ($Task.PSObject.Properties[$name]) { $Task.PSObject.Properties.Remove($name) }
    }
}

function Add-DeliveryProgress([string]$TaskId, [string]$Event, [string]$Detail, [hashtable]$Extra) {
    try {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $TaskId
            if ($task) {
                Add-TaskProgressEvent $task $Event $Detail $Extra
                if ($Extra) {
                    if ($Extra.ContainsKey('fingerprint')) {
                        $task | Add-Member -NotePropertyName failure_signature -NotePropertyValue ([string]$Extra['fingerprint']) -Force
                    }
                    if ($Extra.ContainsKey('tip')) {
                        $task | Add-Member -NotePropertyName failure_tip -NotePropertyValue ([string]$Extra['tip']) -Force
                    }
                    if ($Extra.ContainsKey('kind')) {
                        $task | Add-Member -NotePropertyName failure_kind -NotePropertyValue ([string]$Extra['kind']) -Force
                    }
                }
                if ($Event -eq 'checks-passed') { Clear-FailureFields $task }
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
    } catch { }
    $fields = Get-EventLogFields $Event $task $Detail
    Write-RunnerLog $Detail $fields.Actor $fields.Stage
}

# The CLI prints a model-resolution banner on stderr for a preset model name.
# It is not a task failure; never record it as last_error.
function Get-MeaningfulError([string]$Stderr) {
    $lines = @($Stderr -split "`r?`n" |
        ForEach-Object { $_.Trim() } |
        Where-Object { $_ -and $_ -notmatch '^\[claude-code:' })
    if ($lines.Count -eq 0) { return 'claude exited without a diagnostic' }
    $preferred = @($lines | Where-Object { $_ -match '(?i)\b(error|fatal|exception|denied|failed|not found)\b' } | Select-Object -First 1)
    $text = if ($preferred.Count -gt 0) { [string]$preferred[0] } else { [string]$lines[0] }
    if ($text.Length -gt 300) { $text = $text.Substring(0, 300) + '...' }
    Remove-CredentialText $text
}

function Get-TaskBranchTip([string]$Branch, [string]$RepoRoot = $script:RepoRoot) {
    if (-not $Branch) { return '' }
    foreach ($ref in @("refs/heads/$Branch", "refs/remotes/origin/$Branch")) {
        $tip = [string](& git -C $RepoRoot rev-parse --verify --quiet $ref 2>$null)
        if ($LASTEXITCODE -eq 0 -and $tip) { return $tip.Trim() }
    }
    ''
}

# The last failed CI log, bounded, for the triage and repair briefs. The
# runner is the information authority: fetch it once and hand it to the agent
# instead of making every child rediscover `gh run view --log-failed`.
function Get-CiFailureExcerpt([string]$PrNumber) {
    if (-not $PrNumber) { return '' }
    $cacheKey = "pr:$PrNumber"
    if ($script:CiExcerptCache.ContainsKey($cacheKey)) { return [string]$script:CiExcerptCache[$cacheKey] }
    $excerpt = ''
    try {
        $checks = @(gh pr checks $PrNumber --json name,state,bucket,link 2>$null | ConvertFrom-Json)
        $seenRuns = @{}
        foreach ($check in $checks) {
            $failed = ([string]$check.bucket -eq 'fail') -or ([string]$check.state -in @('FAILURE', 'ERROR'))
            if (-not $failed) { continue }
            $link = [string]$check.link
            if ($link -notmatch '/actions/runs/(\d+)') { continue }
            $runId = $Matches[1]
            if ($seenRuns.ContainsKey($runId)) { continue }
            $seenRuns[$runId] = $true
            $log = @(& gh run view $runId --log-failed 2>$null)
            if ($LASTEXITCODE -ne 0 -or -not $log) { continue }
            $lines = @($log |
                ForEach-Object { [regex]::Replace([string]$_, '\x1B\[[0-9;]*[A-Za-z]', '') } |
                Where-Object {
                    $_ -match '(?i)\bFAIL\b|error\[|panicked at|assertion|expected|SQLSTATE|HYC\d' -and
                    $_ -notmatch '^\s*##\[group\]'
                })
            if ($lines.Count -eq 0) { $lines = @($log | Select-Object -Last 40) }
            else { $lines = @($lines | Select-Object -Last 40) }
            $excerpt += ("### {0}`n{1}`n" -f [string]$check.name, (($lines -join "`n")))
        }
    } catch { }
    $excerpt = Remove-CredentialText $excerpt
    if ($excerpt.Length -gt $script:CiExcerptMaxChars) {
        # Keep the tail: the failing assertion and error lines are at the end.
        $excerpt = "...(truncated)`n" + $excerpt.Substring($excerpt.Length - $script:CiExcerptMaxChars)
    }
    $script:CiExcerptCache[$cacheKey] = $excerpt
    $excerpt
}

# Normalize a CI failure line so two runs that differ only in timestamps,
# durations, temp paths, or ANSI color produce the same fingerprint.
function Get-NormalizedFailureLine([string]$Line) {
    if (-not $Line) { return '' }
    $value = [regex]::Replace([string]$Line, '\x1B\[[0-9;]*[A-Za-z]', '')
    $value = [regex]::Replace($value, '\d{4}-\d{2}-\d{2}T[0-9:.]+Z?', '')
    $value = [regex]::Replace($value, '\b\d+(\.\d+)?\s*(ms|s|m|min|sec)\b', '')
    $value = [regex]::Replace($value, '(?i)[A-Z]:\\[^\s''"]+', '<path>')
    $value = [regex]::Replace($value, '(?i)/(?:tmp|var/folders)/[^\s''"]+', '<path>')
    # A repair can shift an assertion line; the line/column is not part of the
    # failure identity.
    $value = [regex]::Replace($value, '(?i)(\.[A-Za-z0-9_]+):\d+(?::\d+)?', '$1')
    $value.Trim()
}

# A failure fingerprint excludes the branch tip: a repair changes the tip but
# must still be recognized as the same failure if the assertion did not change.
function Get-CiFailureFingerprint([string]$PrNumber, [string[]]$Failures, [string]$Kind = 'deterministic') {
    $names = @($Failures | ForEach-Object { [string]$_ } | Sort-Object)
    $signature = ($names -join ';')
    $firstLine = ''
    if ($Kind -eq 'deterministic') {
        $excerpt = Get-CiFailureExcerpt $PrNumber
        if ($excerpt) {
            # Prefer an explicit failure line over a SKIP/PASS line that
            # happens to contain "expected".
            # Sort and dedupe: gh pr checks ordering is not stable, and the
            # same failure must fingerprint the same across runs.
            $candidate = @($excerpt -split "`r?`n" |
                Where-Object { $_ -match '(?i)\bFAIL\b|error\[|panicked at|assertion' } |
                Sort-Object -Unique |
                Select-Object -First 1)
            if ($candidate.Count -eq 0) {
                $candidate = @($excerpt -split "`r?`n" |
                    Where-Object { $_ -match '(?i)\bexpected\b' } |
                    Sort-Object -Unique |
                    Select-Object -First 1)
            }
            if ($candidate.Count -gt 0) { $firstLine = [string]$candidate[0] }
        }
    }
    $firstLine = Get-NormalizedFailureLine $firstLine
    if ($firstLine.Length -gt 200) { $firstLine = $firstLine.Substring(0, 200) }
    $payload = if ($firstLine) { '{0}|{1}' -f $signature, $firstLine } else { $signature }
    $sha = [System.Security.Cryptography.SHA256]::Create()
    try {
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($payload)
        $hash = ($sha.ComputeHash($bytes) | ForEach-Object { $_.ToString('x2') }) -join ''
    } finally { $sha.Dispose() }
    [pscustomobject]@{
        Fingerprint = $hash.Substring(0, 16)
        Names       = $signature
        FirstLine   = $firstLine
        Kind        = $Kind
    }
}

# Record one checks-failed event with its failure fingerprint and the tip that
# produced it. The next claim compares these fields to the current tip.
function Add-ChecksFailedProgress([string]$TaskId, [string]$PrNumber, [string]$Branch, [string[]]$Failures, [string]$Kind, [string]$Detail) {
    $tip = Get-TaskBranchTip $Branch
    $info = Get-CiFailureFingerprint $PrNumber $Failures $Kind
    Add-DeliveryProgress $TaskId 'checks-failed' $Detail @{
        fingerprint = $info.Fingerprint
        tip         = $tip
        kind        = $Kind
        scheme      = 'distinct-v1'
        names       = $info.Names
    }
}

function Get-DeliveryFailureInfo($Task) {
    $result = [pscustomobject]@{ Fingerprint = ''; Tip = ''; Kind = '' }
    # Task-level fields are the fallback when no checks-failed event carries
    # the fingerprint (legacy records, or a task field written by a repair).
    if ($Task.PSObject.Properties['failure_signature'] -and $Task.failure_signature) { $result.Fingerprint = [string]$Task.failure_signature }
    if ($Task.PSObject.Properties['failure_tip'] -and $Task.failure_tip) { $result.Tip = [string]$Task.failure_tip }
    if ($Task.PSObject.Properties['failure_kind'] -and $Task.failure_kind) { $result.Kind = [string]$Task.failure_kind }
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $result }
    $entries = @($Task.progress)
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$entries[$i].event -ne 'checks-failed') { continue }
        $entry = $entries[$i]
        if ($entry.PSObject.Properties['fingerprint'] -and $entry.fingerprint) { $result.Fingerprint = [string]$entry.fingerprint }
        elseif ($Task.PSObject.Properties['failure_signature'] -and $Task.failure_signature) { $result.Fingerprint = [string]$Task.failure_signature }
        if ($entry.PSObject.Properties['tip'] -and $entry.tip) { $result.Tip = [string]$entry.tip }
        elseif ($Task.PSObject.Properties['failure_tip'] -and $Task.failure_tip) { $result.Tip = [string]$Task.failure_tip }
        if ($entry.PSObject.Properties['kind'] -and $entry.kind) { $result.Kind = [string]$entry.kind }
        elseif ($Task.PSObject.Properties['failure_kind'] -and $Task.failure_kind) { $result.Kind = [string]$Task.failure_kind }
        break
    }
    return $result
}

# True when the last N checks-failed events name the same deterministic
# failure on the current tip. A retry would run the same tree and the same
# checks, so the runner blocks instead of spending another attempt. A runner
# fix changes the checks without changing the branch tip, so a checks-failed
# entry recorded before the last `tooling-fix-merged` (or `runner-reloaded`)
# event no longer predicts the next run and is ignored.
function Get-IdenticalDeliveryBlock($Task, [string]$Tip = '') {
    if ([string]$Task.stage -ne 'pr_open') { return $false }
    if (-not $Tip) { $Tip = Get-TaskBranchTip ([string]$Task.branch) }
    if (-not $Tip) { return $false }
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    $entries = @($Task.progress)
    $start = 0
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$entries[$i].event -in @('tooling-fix-merged', 'runner-reloaded')) {
            $start = $i + 1
            break
        }
    }
    $failures = @()
    for ($i = $start; $i -lt $entries.Count; $i++) {
        if ([string]$entries[$i].event -eq 'checks-failed') { $failures += $entries[$i] }
    }
    if ($failures.Count -lt $script:IdenticalDeliveryFingerprints) { return $false }
    $recent = @($failures | Select-Object -Last $script:IdenticalDeliveryFingerprints)
    $fingerprint = ''
    foreach ($entry in $recent) {
        $fp = if ($entry.PSObject.Properties['fingerprint']) { [string]$entry.fingerprint } else { '' }
        $entryTip = if ($entry.PSObject.Properties['tip']) { [string]$entry.tip } else { '' }
        $kind = if ($entry.PSObject.Properties['kind']) { [string]$entry.kind } else { '' }
        if (-not $fp -or -not $entryTip -or $kind -ne 'deterministic') { return $false }
        if ($entryTip -ne $Tip) { return $false }
        if (-not $fingerprint) { $fingerprint = $fp }
        elseif ($fingerprint -ne $fp) { return $false }
    }
    $true
}

# A task whose deliverable is under .claude/ cannot run in a non-interactive
# lane: the harness denies the write, and Edit(**) does not override it. The
# queue must reject it at intake rather than spawning an architect that is
# guaranteed to fail.
# A .claude segment is guarded wherever it appears (repo root or nested).
function Test-SensitivePath([string]$Path) {
    $normalized = ([string]$Path).Trim() -replace '\\', '/'
    $normalized = $normalized -replace '^\./', ''
    $normalized = $normalized.Trim('/')
    if (-not $normalized) { return $false }
    ($normalized -match '(^|/)\.claude(/|$)')
}

# A clause ending in a negation means the text before a sensitive-path
# mention restricts it rather than asking for a deliverable. Contractions such
# as "cannot", "can't", and "doesn't" carry the same negation.
function Test-NegatedPrefix([string]$Prefix) {
    if (-not $Prefix) { return $false }
    $Prefix -match '(?i)(\bnot\b|\bno\b|\bnever\b|\bwithout\b|\brather than\b|\bcannot\b|\bcan''t\b|\bunable to\b|\bisn''t\b|\bdoesn''t\b|\bdon''t\b|\bwon''t\b)[^.;\n]*$'
}

function Get-SensitiveDeliverableReason($Task, [switch]$TouchesOnly) {
    foreach ($touch in @(Get-TaskTouches $Task)) {
        if (Test-SensitivePath $touch) {
            return ("deliverable under .claude/: {0} (the non-interactive lane cannot approve the sensitive-path prompt)" -f $touch)
        }
    }
    if ($TouchesOnly) { return '' }
    $text = @()
    foreach ($field in @('title', 'goal', 'notes', 'spec')) {
        if ($Task.PSObject.Properties[$field] -and $Task.$field) { $text += [string]$Task.$field }
    }
    $joined = ($text -join ' ')
    $match = [regex]::Match($joined, '(?i)\b(write|create|edit|update|add|modify|place|save|draft|make|put)\b[^.\n]{0,60}\.claude[/\\]')
    if ($match.Success) {
        # "do not write under .claude/" or "the lane cannot edit .claude/..."
        # is a restriction, not a deliverable.
        $prefix = $joined.Substring(0, $match.Index)
        if (-not (Test-NegatedPrefix $prefix)) {
            return 'the task text asks for a .claude/ deliverable (the non-interactive lane cannot approve the sensitive-path prompt)'
        }
    }
    ''
}

function Set-TaskFailure($task, [string]$Message) {
    $Message = Remove-CredentialText $Message
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $current = Find-Task $queue $task.id
        if (-not $current -or $current.status -eq 'done' -or $current.status -eq 'blocked') { return }
        $current.claimed_at = $null
        $current.claimed_by_pid = $null
        $current.last_error = $Message
        if ([int]$current.attempts -ge (Get-MaxAttempts $queue)) {
            $current.status = 'blocked'
        } else {
            $current.status = 'pending'
        }
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
}

# A repair run that exits without reaching reviewed/done found nothing it could
# fix (or could not fix it minimally). Block once with an operator marker
# instead of retrying the same brief; the operator fixes the branch outside the
# queue and runs -MarkReady to resume delivery from the marker.
function Set-TaskRepairBlock([string]$TaskId, [string]$Reason, [string]$Detail) {
    $Reason = Remove-CredentialText $Reason
    $Detail = Remove-CredentialText $Detail
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $current = Find-Task $queue $TaskId
        if ($current -and $current.status -eq 'claimed') {
            $current.status = 'blocked'
            $current | Add-Member -NotePropertyName last_error -NotePropertyValue ('operator block: {0}' -f $Reason) -Force
            $current.claimed_at = $null
            $current.claimed_by_pid = $null
            Add-TaskProgressEvent $current 'repair-no-fix' $Detail
            Add-TaskProgressEvent $current 'blocked' ('operator: {0}' -f $Reason)
            Save-Queue $queue
        }
    } finally {
        $lock.Dispose()
    }
}
