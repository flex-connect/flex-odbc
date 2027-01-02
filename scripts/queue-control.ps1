<#
.SYNOPSIS
The operator mutation surface for the flex-odbc task queue.

.DESCRIPTION
Every queue write outside a lane run goes through this script: add one task
record, apply a proposal, remove, move a lane, block, unblock, mark done,
exclude a grouped-task sub-item, or checkpoint progress. Each command takes the shared queue lock
(`tasks.json.lock`), re-reads the queue, updates only what it owns, and saves
through the runner's temp-file-plus-move path. The runner only runs lanes and
reports; it no longer exposes these switches.

`-AddTask` and `-ApplyProposal` create the default queue skeleton when the queue
file does not exist. That is the only place the file is first created.

`-ApplyProposal` reads one proposal file:

  {"version":1,"created_at":"<ISO-8601 Z>","mode":"full"|"adds",
   "operations":[
     {"op":"add","task":{...}},
     {"op":"update","id":"<id>","fields":{...}},
     {"op":"remove","id":"<id>"}
   ]}

It validates the whole proposal before writing anything. `-AddsOnly` refuses
any operation whose `op` is not `add`. A task whose `touches` overlap
`.claude/` cannot run in a non-interactive lane, so `add` and `update` refuse
it; pass `-AllowSensitiveDeliverable` to record the task as
`sensitive_deliverable` instead (the runner still will not run it). `add`
skips an id that is already live or
repeated earlier in the proposal; `update` and `remove` refuse an unknown id;
`remove` refuses a claimed task. `update` accepts only the planning fields
`title`, `goal`, `phase`, `reference_url`, `spec`, `branch`, `depends_on`,
`queue`, `touches`, `closes`, and `notes`; it always preserves `status`, `stage`, `pr`,
`attempts`, the claimed fields, `progress`, and `finished_at`, and it preserves
`branch` and `queue` when the live task is not `pending`.

A grouped task lists the tracking items it must close in its optional
`closes` array (item ids of any kind). `-ExcludeSubItem <task-id> -DefId
<item-id> [-Detail '<reason>']` (the parameter also accepts `-ItemId`) removes
one id from that array during implementation and records a `sub-item-excluded`
progress event; the item stays open in docs/tracking/items/ and is no longer
required for the task to close.

`-Checkpoint <task-id> -Stage reviewed` is refused until the task has reached
stage `implemented`; the runner opens the PR early at `implemented`, so a task
that jumps from `fixture_committed` to `reviewed` would never push its branch
during review.

.EXAMPLE
.\scripts\queue-control.ps1 -Checkpoint 5-sqlgetcursornamew -Event coder-start -Detail 'spawned task-coder'
.\scripts\queue-control.ps1 -AddTask .\.local\queue\new-task.json
.\scripts\queue-control.ps1 -ApplyProposal .\.local\queue\proposals\20261212-101500.json
.\scripts\queue-control.ps1 -ApplyProposal .\.local\queue\proposals\20261212-101500.json -AddsOnly
.\scripts\queue-control.ps1 -Block 5-sqlgetcursornamew -Reason 'waiting on a decision'
.\scripts\queue-control.ps1 -Unblock 5-sqlgetcursornamew
.\scripts\queue-control.ps1 -MarkReady 5-sqlgetcursornamew -Detail 'operator: replayed onto main; gate pass'
.\scripts\queue-control.ps1 -Done 5-sqlgetcursornamew
.\scripts\queue-control.ps1 -Remove 5-sqlgetcursornamew
.\scripts\queue-control.ps1 -SetLane 5-sqlgetcursornamew -QueueNumber 2
.\scripts\queue-control.ps1 -ExcludeSubItem 5-sqlgetcursornamew -DefId ARC921-alpha-issue -Detail 'stays open as a follow-up'
.\scripts\queue-control.ps1 -SelfTest
#>
[CmdletBinding()]
param(
    [string]$QueuePath = (Join-Path (Split-Path -Parent $PSScriptRoot) '.local\queue\tasks.json'),
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [int]$QueueNumber = 0,
    [string]$AddTask,
    [string]$ApplyProposal,
    [switch]$AddsOnly,
    [switch]$AllowSensitiveDeliverable,
    [string]$Remove,
    [string]$SetLane,
    [string]$Block,
    [string]$Reason,
    [string]$Unblock,
    [string]$MarkReady,
    [string]$Done,
    [string]$Checkpoint,
    [string]$ExcludeSubItem,
    [Alias('ItemId')]
    [string]$DefId,
    [string]$Event,
    [string]$Detail,
    [string]$Stage,
    # Untyped on purpose: an unbound [string] coerces to '' and would make an
    # omitted -Notes indistinguishable from -Notes ''.
    $Notes,
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

# Dot-sourcing the runner rebinds same-named variables from its own param
# block, so keep our own bound values first and restore them afterwards.
$controlQueuePath = $QueuePath
$controlRepoRoot = $RepoRoot
$controlQueueNumber = $QueueNumber
$controlQueueNumberSet = $PSBoundParameters.ContainsKey('QueueNumber')
$controlAddTask = $AddTask
$controlApplyProposal = $ApplyProposal
$controlAddsOnly = [bool]$AddsOnly
$controlAllowSensitiveDeliverable = [bool]$AllowSensitiveDeliverable
$controlRemove = $Remove
$controlSetLane = $SetLane
$controlBlock = $Block
$controlReason = $Reason
$controlUnblock = $Unblock
$controlMarkReady = $MarkReady
$controlDone = $Done
$controlCheckpoint = $Checkpoint
$controlExcludeSubItem = $ExcludeSubItem
$controlDefId = $DefId
$controlEvent = $Event
$controlDetail = $Detail
$controlStage = $Stage
$controlNotes = $Notes
$controlSelfTest = [bool]$SelfTest

# Load the queue helpers from the runner. Its main entrypoint does not run when
# the file is dot-sourced.
. (Join-Path $PSScriptRoot 'queue-runner.ps1')

$QueuePath = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($controlQueuePath)
$RepoRoot = $controlRepoRoot
$QueueNumber = $controlQueueNumber
$script:QueueNumberSet = $controlQueueNumberSet
$AddTask = $controlAddTask
$ApplyProposal = $controlApplyProposal
$AddsOnly = $controlAddsOnly
$AllowSensitiveDeliverable = $controlAllowSensitiveDeliverable
$Remove = $controlRemove
$SetLane = $controlSetLane
$Block = $controlBlock
$Reason = $controlReason
$Unblock = $controlUnblock
$MarkReady = $controlMarkReady
$Done = $controlDone
$Checkpoint = $controlCheckpoint
$ExcludeSubItem = $controlExcludeSubItem
$DefId = $controlDefId
$Event = $controlEvent
$Detail = $controlDetail
$Stage = $controlStage
$Notes = $controlNotes
$SelfTest = $controlSelfTest
$script:RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path

$script:ProposalUpdateFields = @(
    'title', 'goal', 'phase', 'reference_url', 'spec', 'branch',
    'depends_on', 'queue', 'touches', 'closes', 'notes'
)

function New-QueueSkeleton {
    [pscustomobject]@{
        version                  = 1
        updated_at               = (Get-UtcNow)
        lease_minutes            = 180
        task_timeout_minutes     = 150
        stage_timeout_minutes    = 60
        check_wait_minutes       = 15
        conflict_repair_attempts = 3
        max_attempts             = 3
        tasks                    = @()
    }
}

# Create the default skeleton exactly once. AddTask and ApplyProposal call this;
# every other command keeps the runner's "queue not found" refusal.
function Initialize-QueueFile {
    if (Test-Path -LiteralPath $QueuePath) { return }
    $lock = Enter-QueueLock
    try {
        if (-not (Test-Path -LiteralPath $QueuePath)) {
            New-QueueSkeleton | ConvertTo-Json -Depth 20 |
                Set-Content -LiteralPath $QueuePath -Encoding utf8
        }
    } finally {
        $lock.Dispose()
    }
}

function Read-Proposal([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { throw "Proposal not found: $Path" }
    try {
        $proposal = Get-Content -LiteralPath $Path -Raw | ConvertFrom-Json
    } catch {
        throw "Could not read proposal JSON from '$Path': $($_.Exception.Message)"
    }
    if ($null -eq $proposal -or $proposal -is [array]) {
        throw 'Proposal must be one JSON object.'
    }
    if (-not $proposal.PSObject.Properties['version'] -or [int]$proposal.version -ne 1) {
        throw "Proposal version must be 1 (got '$($proposal.version)')."
    }
    if (-not $proposal.PSObject.Properties['mode'] -or [string]$proposal.mode -notin @('full', 'adds')) {
        throw "Proposal mode must be 'full' or 'adds' (got '$($proposal.mode)')."
    }
    if (-not $proposal.PSObject.Properties['operations']) {
        throw 'Proposal has no operations array.'
    }
    $proposal | Add-Member -NotePropertyName operations -NotePropertyValue @($proposal.operations) -Force
    $proposal
}

# The lane harness denies writes under .claude/ even when the task's own
# permissions would allow them, so a deliverable there can never finish in a
# non-interactive lane. Get-SensitiveDeliverableReason (queue-runner) decides
# whether a task overlaps that guarded path; we reject it at intake unless the
# operator explicitly records it with -AllowSensitiveDeliverable.
function Get-QcSensitivePaths($Task) {
    @(Get-TaskTouches $Task | Where-Object { Test-SensitivePath ([string]$_) })
}

function Get-QcSensitiveReason($Task) {
    $reason = Get-SensitiveDeliverableReason $Task
    # Belt and braces: decide from the raw touches too, so a helper that only
    # inspects task text cannot let a .claude/ touch through.
    $paths = @(Get-QcSensitivePaths $Task)
    if (-not $reason -and $paths.Count -gt 0) {
        $reason = "deliverable under .claude/: $($paths -join ', ') (the non-interactive lane cannot approve the sensitive-path prompt)"
    }
    $reason
}

function Assert-SensitiveDeliverableAllowed($Task, [string]$Context) {
    $reason = Get-QcSensitiveReason $Task
    if (-not $reason) { return $false }
    if (-not $AllowSensitiveDeliverable) {
        $paths = @(Get-QcSensitivePaths $Task)
        $where = if ($paths.Count -gt 0) { $paths -join ', ' } else { $reason }
        throw ("{0} is a sensitive deliverable ({1}): {2}. The non-interactive lane cannot approve the .claude/** write prompt. Remove the .claude/ path from touches (or the text that asks for it), or pass -AllowSensitiveDeliverable to record the task as sensitive (it will still not run in a lane)." -f $Context, $where, $reason)
    }
    $true
}

function Assert-ProposalAddTask($Task) {
    if ($null -eq $Task -or $Task -is [array] -or $Task -isnot [pscustomobject]) {
        throw '-ApplyProposal add needs one task object.'
    }
    $id = if ($Task.PSObject.Properties['id']) { [string]$Task.id } else { '' }
    if (-not $id) { throw '-ApplyProposal add task record has no id.' }
    if ($id -notmatch '^[A-Za-z0-9][A-Za-z0-9_.-]*$') {
        throw "-ApplyProposal add task id '$id' must be a slug (letters, digits, '.', '_', '-'); '/' and path separators are not allowed."
    }
    [void](Get-TaskLane $Task)
    if ($Task.PSObject.Properties['branch'] -and $Task.branch) {
        $branchError = Get-TaskBranchError ([string]$Task.branch)
        if ($branchError) { throw "-ApplyProposal $branchError." }
    }
    [void](Assert-SensitiveDeliverableAllowed $Task "-ApplyProposal add task '$id'")
    $status = if ($Task.PSObject.Properties['status']) { [string]$Task.status } else { 'pending' }
    if ($status -ne 'pending') {
        throw "-ApplyProposal adds a pending task (got '$status')."
    }
    $id
}

function Invoke-ApplyProposalToQueue([string]$Path) {
    $proposal = Read-Proposal $Path
    $operations = @($proposal.operations)
    $lock = Enter-QueueLock
    try {
        $queue = if (Test-Path -LiteralPath $QueuePath) { Read-Queue } else { New-QueueSkeleton }
        $present = @{}
        # Adds earlier in this proposal are not in $queue yet; remember their
        # records so a later update can validate the merged touches.
        $pendingTasks = @{}
        foreach ($task in (Get-Tasks $queue)) {
            if ($task.PSObject.Properties['id']) { $present[[string]$task.id] = [string]$task.status }
        }
        # Validate every operation against the queue the proposal would produce.
        # Nothing is written until the whole proposal passes.
        $plan = [System.Collections.Generic.List[object]]::new()
        $index = 0
        foreach ($op in $operations) {
            $index++
            if ($null -eq $op -or $op -is [array] -or $op -isnot [pscustomobject]) {
                throw "Operation $index is not an object."
            }
            $kind = if ($op.PSObject.Properties['op']) { [string]$op.op } else { '' }
            if ($kind -notin @('add', 'update', 'remove')) {
                throw "Operation $index has unknown op '$kind'."
            }
            if ($AddsOnly -and $kind -ne 'add') {
                throw "-AddsOnly refuses operation $index ('$kind'); only add operations are allowed."
            }
            $id = ''
            $skip = $false
            if ($kind -eq 'add') {
                $task = $op.task
                $id = if ($null -ne $task -and $task -isnot [array] -and $task.PSObject.Properties['id']) {
                    [string]$task.id
                } else {
                    ''
                }
                if ($id -and $present.ContainsKey($id)) {
                    $skip = $true
                } else {
                    $id = Assert-ProposalAddTask $task
                    $present[$id] = 'pending'
                    $pendingTasks[$id] = $task
                }
            } elseif ($kind -eq 'update') {
                $id = if ($op.PSObject.Properties['id']) { [string]$op.id } else { '' }
                if (-not $id) { throw "Operation $index (update) has no id." }
                if (-not $present.ContainsKey($id)) {
                    throw "Operation $index (update) names unknown task '$id'."
                }
                $fields = $op.fields
                if ($null -eq $fields -or $fields -is [array] -or $fields -isnot [pscustomobject]) {
                    throw "Operation $index (update) has no fields object."
                }
                foreach ($name in @($fields.PSObject.Properties.Name)) {
                    if ($name -notin $script:ProposalUpdateFields) {
                        throw "Operation $index (update) names field '$name', which is not a planning field."
                    }
                }
                if ($fields.PSObject.Properties['queue']) {
                    $laneProbe = [pscustomobject]@{ id = $id; queue = $fields.queue }
                    [void](Get-TaskLane $laneProbe)
                }
                if ($fields.PSObject.Properties['branch'] -and $fields.branch) {
                    $branchError = Get-TaskBranchError ([string]$fields.branch)
                    if ($branchError) { throw "Operation $index (update) $branchError." }
                }
                if ($fields.PSObject.Properties['closes']) {
                    $closes = ConvertTo-QueueTaskCloses $fields.closes "Operation $index (update) task '$id'"
                    $fields | Add-Member -NotePropertyName closes -NotePropertyValue @($closes) -Force
                }
                # Validate against the task the update would leave behind: new
                # fields when supplied, otherwise the live ones. The helper
                # also scans title/goal/notes/spec, so pass all of them.
                $liveTask = if ($pendingTasks.ContainsKey($id)) { $pendingTasks[$id] } else { Find-Task $queue $id }
                $mergedTask = [pscustomobject]@{ id = $id }
                foreach ($name in @('title', 'goal', 'notes', 'spec', 'touches')) {
                    $value = if ($fields.PSObject.Properties[$name]) {
                        $fields.$name
                    } elseif ($null -ne $liveTask -and $liveTask.PSObject.Properties[$name]) {
                        $liveTask.$name
                    } else {
                        $null
                    }
                    if ($name -eq 'touches') { $value = @($value) }
                    $mergedTask | Add-Member -NotePropertyName $name -NotePropertyValue $value -Force
                }
                [void](Assert-SensitiveDeliverableAllowed $mergedTask "Operation $index (update) task '$id'")
            } else {
                $id = if ($op.PSObject.Properties['id']) { [string]$op.id } else { '' }
                if (-not $id) { throw "Operation $index (remove) has no id." }
                if (-not $present.ContainsKey($id)) {
                    throw "Operation $index (remove) names unknown task '$id'."
                }
                if ($present[$id] -eq 'claimed') {
                    throw "Task '$id' is claimed; wait for the runner to release it before removing."
                }
                $present.Remove($id)
            }
            $plan.Add([pscustomobject]@{ Kind = $kind; Op = $op; Id = $id; Skip = $skip })
        }

        $added = 0
        $updated = 0
        $removed = 0
        $skipped = 0
        foreach ($entry in $plan) {
            if ($entry.Kind -eq 'add') {
                if ($entry.Skip) {
                    $skipped++
                } else {
                    # Validation above guarantees a sensitive add only reaches
                    # here with -AllowSensitiveDeliverable. Stamp it so the
                    # runner's pre-claim check still refuses to run it.
                    if ($AllowSensitiveDeliverable -and (Get-QcSensitiveReason $entry.Op.task)) {
                        $entry.Op.task | Add-Member -NotePropertyName sensitive_deliverable -NotePropertyValue $true -Force
                    }
                    [void](Add-QueueTaskRecord $queue $entry.Op.task -AllowSensitiveDeliverable:$AllowSensitiveDeliverable)
                    $added++
                }
            } elseif ($entry.Kind -eq 'update') {
                $task = Find-Task $queue $entry.Id
                $fields = $entry.Op.fields
                $preserveLaneAndBranch = ([string]$task.status) -ne 'pending'
                foreach ($name in @($fields.PSObject.Properties.Name)) {
                    if ($preserveLaneAndBranch -and ($name -eq 'branch' -or $name -eq 'queue')) { continue }
                    $task | Add-Member -NotePropertyName $name -NotePropertyValue $fields.$name -Force
                }
                # Keep the stamp truthful for the touches the update produced:
                # set it only when they remain sensitive, clear a stale one.
                if (Get-QcSensitiveReason $task) {
                    if ($AllowSensitiveDeliverable) {
                        $task | Add-Member -NotePropertyName sensitive_deliverable -NotePropertyValue $true -Force
                    }
                } elseif ($task.PSObject.Properties['sensitive_deliverable']) {
                    $task.PSObject.Properties.Remove('sensitive_deliverable')
                }
                $updated++
            } else {
                $queue.tasks = @(Get-Tasks $queue | Where-Object { $_.id -ne $entry.Id })
                $removed++
            }
        }
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    Write-Host ("proposal applied: {0} added, {1} updated, {2} removed, {3} skipped" -f `
            $added, $updated, $removed, $skipped)
}

function Assert-QcTrue {
    param([bool]$Condition, [string]$Case, [string]$Detail)
    if (-not $Condition) { throw "FAIL ${Case}: $Detail" }
}

function Assert-QcEqual {
    param($Actual, $Expected, [string]$Case, [string]$Detail)
    if ($Actual -ne $Expected) {
        throw ("FAIL {0}: {1} (expected '{2}', got '{3}')" -f $Case, $Detail, $Expected, $Actual)
    }
}

function Write-QcJson([string]$Path, $Value) {
    [System.IO.File]::WriteAllText($Path, ($Value | ConvertTo-Json -Depth 20), [System.Text.UTF8Encoding]::new($false))
}

function Read-QcQueue([string]$Path) {
    if (-not (Test-Path -LiteralPath $Path)) { return $null }
    Get-Content -Raw -LiteralPath $Path | ConvertFrom-Json
}

function Get-QcTask($Queue, [string]$Id) {
    @($Queue.tasks | Where-Object { $_.id -eq $Id })[0]
}

function Get-QcBytes([string]$Path) { [System.IO.File]::ReadAllBytes($Path) }

function Test-QcBytesEqual([byte[]]$Left, [byte[]]$Right) {
    if ($Left.Length -ne $Right.Length) { return $false }
    for ($i = 0; $i -lt $Left.Length; $i++) {
        if ($Left[$i] -ne $Right[$i]) { return $false }
    }
    $true
}

function Invoke-QueueControlSelfTests {
    $scriptPath = $PSCommandPath
    $testDir = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-control-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $testDir -Force | Out-Null
    $testQueue = Join-Path $testDir 'tasks.json'
    try {
        # --- add ------------------------------------------------------------
        $addFile = Join-Path $testDir 'add-one.json'
        Write-QcJson $addFile ([pscustomobject]@{
                id = 'add-one'; title = 'Add one'; phase = 7; goal = 'g'
                branch = 'feat/add-one'; queue = 1; touches = @('scripts/')
                depends_on = @(); status = 'pending'; stage = 'new'
            })
        & $scriptPath -AddTask $addFile -QueuePath $testQueue | Out-Null
        Assert-QcTrue (Test-Path -LiteralPath $testQueue) 'add' '-AddTask creates the queue skeleton'
        $queue = Read-QcQueue $testQueue
        Assert-QcEqual $queue.version 1 'add' 'the skeleton carries version 1'
        Assert-QcEqual $queue.lease_minutes 180 'add' 'the skeleton carries lease_minutes'
        Assert-QcEqual $queue.task_timeout_minutes 150 'add' 'the skeleton carries task_timeout_minutes'
        Assert-QcEqual $queue.stage_timeout_minutes 60 'add' 'the skeleton carries stage_timeout_minutes'
        Assert-QcEqual $queue.check_wait_minutes 15 'add' 'the skeleton carries check_wait_minutes'
        Assert-QcEqual $queue.conflict_repair_attempts 3 'add' 'the skeleton carries conflict_repair_attempts'
        Assert-QcEqual $queue.max_attempts 3 'add' 'the skeleton carries max_attempts'
        $task = Get-QcTask $queue 'add-one'
        Assert-QcEqual $task.status 'pending' 'add' 'the added task is pending'
        Assert-QcEqual $task.stage 'new' 'add' 'the added task starts at the new stage'
        Assert-QcEqual $task.attempts 0 'add' 'the added task starts with zero attempts'
        Assert-QcEqual $task.queue 1 'add' 'the added task keeps its lane'
        Write-Host 'PASS add'

        # --- closes-item-id -------------------------------------------------
        $closesQueuePath = Join-Path $testDir 'closes-tasks.json'
        $closesAdd = Join-Path $testDir 'closes-add.json'
        Write-QcJson $closesAdd ([pscustomobject]@{
                id = 'ARC931-group-item'; title = 'Group'; branch = 'feat/f34'; queue = 1
                touches = @('sdk/'); closes = @('FFI931-closes-item', 'ARC921-alpha-issue')
            })
        & $scriptPath -AddTask $closesAdd -QueuePath $closesQueuePath | Out-Null
        $queue = Read-QcQueue $closesQueuePath
        $groupTask = Get-QcTask $queue 'ARC931-group-item'
        Assert-QcEqual (@($groupTask.closes).Count) 2 'closes-item-id' 'closes accepts tracking item ids of any kind'
        Assert-QcEqual $groupTask.closes[0] 'FFI931-closes-item' 'closes-item-id' 'the first closes id is kept'
        Assert-QcEqual $groupTask.closes[1] 'ARC921-alpha-issue' 'closes-item-id' 'the second closes id is kept'
        $badCloses = Join-Path $testDir 'bad-closes.json'
        Write-QcJson $badCloses ([pscustomobject]@{
                id = 'bad'; title = 'Bad'; branch = 'feat/bad'; queue = 1; closes = @('not an id')
            })
        $threw = $false
        try { & $scriptPath -AddTask $badCloses -QueuePath $closesQueuePath | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'closes-item-id' 'a malformed closes id is refused'
        Write-Host 'PASS closes-item-id'

        # --- task-id-slug ---------------------------------------------------
        $slashPath = Join-Path $testDir 'slash-id.json'
        Write-QcJson $slashPath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'fix/slash'; title = 'Slash'; branch = 'fix/slash'; queue = 1 } }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $slashPath -QueuePath $testQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'task-id-slug' 'a proposal add with a slash id is refused'
        Write-Host 'PASS task-id-slug'

        # --- sensitive-deliverable -----------------------------------------
        # A .claude/ deliverable can never run in a non-interactive lane, so
        # intake refuses it; the operator override records it but the runner
        # still blocks it before claiming.
        $sensitiveQueue = Join-Path $testDir 'sensitive.json'
        $sensitiveAdd = Join-Path $testDir 'sensitive-add.json'
        Write-QcJson $sensitiveAdd ([pscustomobject]@{
                id = 'sensitive-one'; title = 'Sensitive'; branch = 'feat/sensitive-one'
                queue = 1; touches = @('.claude/rules/')
            })
        $threw = $false
        try { & $scriptPath -AddTask $sensitiveAdd -QueuePath $sensitiveQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'sensitive-deliverable' 'a direct .claude/ add is refused'
        & $scriptPath -AddTask $sensitiveAdd -QueuePath $sensitiveQueue -AllowSensitiveDeliverable | Out-Null
        $queue = Read-QcQueue $sensitiveQueue
        $sensitiveTask = Get-QcTask $queue 'sensitive-one'
        Assert-QcEqual $sensitiveTask.sensitive_deliverable $true 'sensitive-deliverable' 'the override stamps the direct add'
        $plainAdd = Join-Path $testDir 'plain-add.json'
        Write-QcJson $plainAdd ([pscustomobject]@{
                id = 'plain-one'; title = 'Plain'; branch = 'feat/plain-one'
                queue = 1; touches = @('.claude-foo/')
            })
        & $scriptPath -AddTask $plainAdd -QueuePath $sensitiveQueue | Out-Null
        Assert-QcTrue ($null -ne (Get-QcTask (Read-QcQueue $sensitiveQueue) 'plain-one')) 'sensitive-deliverable' 'a .claude-foo path is allowed'
        $updateSensitive = Join-Path $testDir 'update-sensitive.json'
        Write-QcJson $updateSensitive ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'update'; id = 'plain-one'; fields = [pscustomobject]@{ touches = @('.claude/rules/') } }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $updateSensitive -QueuePath $sensitiveQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'sensitive-deliverable' 'an update to .claude/ is refused'
        $declaredAdd = Join-Path $testDir 'declared-sensitive.json'
        Write-QcJson $declaredAdd ([pscustomobject]@{
                id = 'declared-one'; title = 'Declared'; branch = 'feat/declared-one'
                queue = 1; touches = @('.claude/rules/'); sensitive_deliverable = $true
            })
        $threw = $false
        try { & $scriptPath -AddTask $declaredAdd -QueuePath $sensitiveQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'sensitive-deliverable' 'a self-declared sensitive field does not bypass intake'
        Write-Host 'PASS sensitive-deliverable'

        # --- duplicate-add-skip --------------------------------------------
        $dupPath = Join-Path $testDir 'duplicate.json'
        Write-QcJson $dupPath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'add-one'; title = 'dup' } },
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'add-two'; title = 'Two'; branch = 'feat/add-two'; queue = 1; touches = @('docs/') } },
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'add-two'; title = 'Two again'; branch = 'feat/add-two'; queue = 1; touches = @('docs/') } }
                )
            })
        $out = & $scriptPath -ApplyProposal $dupPath -QueuePath $testQueue 6>&1
        $queue = Read-QcQueue $testQueue
        Assert-QcEqual (@($queue.tasks).Count) 2 'duplicate-add-skip' 'a duplicate add id is not appended twice'
        Assert-QcEqual (@($queue.tasks | Where-Object { $_.id -eq 'add-two' }).Count) 1 'duplicate-add-skip' 'a repeated proposal id is added once'
        Assert-QcTrue ((($out | Out-String) -match '2 skipped')) 'duplicate-add-skip' 'the summary names the skipped count'
        Write-Host 'PASS duplicate-add-skip'

        # --- apply-full -----------------------------------------------------
        $fullPath = Join-Path $testDir 'full.json'
        Write-QcJson $fullPath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'update'; id = 'add-one'; fields = [pscustomobject]@{ title = 'Renamed'; notes = 'n' } },
                    [pscustomobject]@{ op = 'add'; task = [pscustomobject]@{ id = 'add-three'; title = 'Three'; branch = 'feat/add-three'; queue = 1; touches = @('sdk/') } },
                    [pscustomobject]@{ op = 'remove'; id = 'add-two' }
                )
            })
        & $scriptPath -ApplyProposal $fullPath -QueuePath $testQueue | Out-Null
        $queue = Read-QcQueue $testQueue
        $one = Get-QcTask $queue 'add-one'
        Assert-QcEqual $one.title 'Renamed' 'apply-full' 'the update changed the title'
        Assert-QcEqual $one.notes 'n' 'apply-full' 'the update changed notes'
        Assert-QcTrue ($null -ne (Get-QcTask $queue 'add-three')) 'apply-full' 'the add appended the new task'
        Assert-QcTrue ($null -eq (Get-QcTask $queue 'add-two')) 'apply-full' 'the remove dropped the task'
        Write-Host 'PASS apply-full'

        # --- adds-only-refuses-update --------------------------------------
        $bytes = Get-QcBytes $testQueue
        $updatePath = Join-Path $testDir 'update-only.json'
        Write-QcJson $updatePath ([pscustomobject]@{
                version = 1; mode = 'adds'; operations = @(
                    [pscustomobject]@{ op = 'update'; id = 'add-one'; fields = [pscustomobject]@{ title = 'x' } }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $updatePath -AddsOnly -QueuePath $testQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'adds-only-refuses-update' 'an update under -AddsOnly is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $testQueue) $bytes) 'adds-only-refuses-update' 'a refused proposal writes nothing'
        Write-Host 'PASS adds-only-refuses-update'

        # --- adds-only-refuses-remove --------------------------------------
        $bytes = Get-QcBytes $testQueue
        $removePath = Join-Path $testDir 'remove-only.json'
        Write-QcJson $removePath ([pscustomobject]@{
                version = 1; mode = 'adds'; operations = @(
                    [pscustomobject]@{ op = 'remove'; id = 'add-three' }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $removePath -AddsOnly -QueuePath $testQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'adds-only-refuses-remove' 'a remove under -AddsOnly is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $testQueue) $bytes) 'adds-only-refuses-remove' 'a refused proposal writes nothing'
        Write-Host 'PASS adds-only-refuses-remove'

        # --- proposal-schema -------------------------------------------------
        $bytes = Get-QcBytes $testQueue
        $schemaCases = @(
            @{ Name = 'missing-version'; Body = [pscustomobject]@{ mode = 'full'; operations = @() } },
            @{ Name = 'bad-version'; Body = [pscustomobject]@{ version = 2; mode = 'full'; operations = @() } },
            @{ Name = 'bad-mode'; Body = [pscustomobject]@{ version = 1; mode = 'merge'; operations = @() } })
        foreach ($case in $schemaCases) {
            $schemaPath = Join-Path $testDir ("schema-$($case.Name).json")
            Write-QcJson $schemaPath $case.Body
            $threw = $false
            try { & $scriptPath -ApplyProposal $schemaPath -QueuePath $testQueue | Out-Null } catch { $threw = $true }
            Assert-QcTrue $threw 'proposal-schema' ("a bad proposal is refused: " + $case.Name)
            Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $testQueue) $bytes) 'proposal-schema' 'a refused proposal writes nothing'
        }
        Write-Host 'PASS proposal-schema'

        # --- update-unknown-id ---------------------------------------------
        $bytes = Get-QcBytes $testQueue
        $unknownPath = Join-Path $testDir 'unknown.json'
        Write-QcJson $unknownPath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'update'; id = 'no-such'; fields = [pscustomobject]@{ title = 'x' } }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $unknownPath -QueuePath $testQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'update-unknown-id' 'an update with an unknown id is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $testQueue) $bytes) 'update-unknown-id' 'a refused proposal writes nothing'
        Write-Host 'PASS update-unknown-id'

        # --- remove-claimed -------------------------------------------------
        $claimedQueue = Join-Path $testDir 'claimed.json'
        Write-QcJson $claimedQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'claimed-one'; title = 'c'; status = 'claimed'; stage = 'implemented'; attempts = 1; queue = 1 }
                )
            })
        $bytes = Get-QcBytes $claimedQueue
        $claimedPath = Join-Path $testDir 'remove-claimed.json'
        Write-QcJson $claimedPath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'remove'; id = 'claimed-one' }
                )
            })
        $threw = $false
        try { & $scriptPath -ApplyProposal $claimedPath -QueuePath $claimedQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'remove-claimed' 'removing a claimed task is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $claimedQueue) $bytes) 'remove-claimed' 'a refused remove writes nothing'
        Write-Host 'PASS remove-claimed'

        # --- update-preserves-non-pending ----------------------------------
        $preserveQueue = Join-Path $testDir 'preserve.json'
        Write-QcJson $preserveQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{
                        id = 'in-flight'; title = 'old'; status = 'claimed'; stage = 'implemented'
                        attempts = 2; queue = 1; branch = 'feat/in-flight'
                        pr = 'https://github.com/flex-connect/flex-odbc/pull/9'
                        claimed_at = '2026-12-01T00:00:00Z'; claimed_by_pid = 1234
                        progress = @([pscustomobject]@{ at = '2026-12-01T00:00:00Z'; event = 'claimed'; detail = 'x' })
                        notes = ''
                    },
                    [pscustomobject]@{ id = 'free'; title = 'free'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1; branch = 'feat/free' }
                )
            })
        $preservePath = Join-Path $testDir 'preserve-proposal.json'
        Write-QcJson $preservePath ([pscustomobject]@{
                version = 1; mode = 'full'; operations = @(
                    [pscustomobject]@{ op = 'update'; id = 'in-flight'; fields = [pscustomobject]@{
                            title = 'new'; queue = 2; branch = 'feat/other'; notes = 'n'
                        }
                    },
                    [pscustomobject]@{ op = 'update'; id = 'free'; fields = [pscustomobject]@{
                            queue = 2; branch = 'fix/free'
                        }
                    }
                )
            })
        & $scriptPath -ApplyProposal $preservePath -QueuePath $preserveQueue | Out-Null
        $queue = Read-QcQueue $preserveQueue
        $live = Get-QcTask $queue 'in-flight'
        Assert-QcEqual $live.title 'new' 'update-preserves-non-pending' 'a planning field is applied'
        Assert-QcEqual $live.notes 'n' 'update-preserves-non-pending' 'notes is applied'
        Assert-QcEqual $live.branch 'feat/in-flight' 'update-preserves-non-pending' 'a claimed task keeps its branch'
        Assert-QcEqual $live.queue 1 'update-preserves-non-pending' 'a claimed task keeps its lane'
        Assert-QcEqual $live.status 'claimed' 'update-preserves-non-pending' 'status is preserved'
        Assert-QcEqual $live.stage 'implemented' 'update-preserves-non-pending' 'stage is preserved'
        Assert-QcEqual $live.attempts 2 'update-preserves-non-pending' 'attempts is preserved'
        Assert-QcEqual $live.pr 'https://github.com/flex-connect/flex-odbc/pull/9' 'update-preserves-non-pending' 'pr is preserved'
        Assert-QcEqual (@($live.progress).Count) 1 'update-preserves-non-pending' 'progress is preserved'
        $free = Get-QcTask $queue 'free'
        Assert-QcEqual $free.queue 2 'update-preserves-non-pending' 'a pending task can be moved to another lane'
        Assert-QcEqual $free.branch 'fix/free' 'update-preserves-non-pending' 'a pending task can change branch'
        Write-Host 'PASS update-preserves-non-pending'

        # --- setlane --------------------------------------------------------
        $opQueue = Join-Path $testDir 'op.json'
        Write-QcJson $opQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'op'; title = 'op'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1; notes = '' },
                    [pscustomobject]@{ id = 'fin'; title = 'fin'; status = 'done'; stage = 'merged'; attempts = 1; queue = 1 }
                )
            })
        & $scriptPath -SetLane 'op' -QueueNumber 2 -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        Assert-QcEqual (Get-QcTask $queue 'op').queue 2 'setlane' '-SetLane moves the task to the requested lane'
        Write-Host 'PASS setlane'

        # --- checkpoint -----------------------------------------------------
        & $scriptPath -Checkpoint 'op' -Event 'gate-start' -Detail 'gate begins' -Stage 'fixture_committed' `
            -Notes 'gate green' -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        $task = Get-QcTask $queue 'op'
        Assert-QcEqual $task.stage 'fixture_committed' 'checkpoint' '-Stage reaches the saved record'
        Assert-QcEqual $task.notes 'gate green' 'checkpoint' '-Notes reaches the saved record'
        Assert-QcEqual (@($task.progress).Count) 1 'checkpoint' '-Event appends one progress entry'
        Assert-QcEqual $task.progress[0].event 'gate-start' 'checkpoint' 'the event slug is recorded'
        Assert-QcTrue ([bool]$task.claimed_at) 'checkpoint' 'the checkpoint refreshes claimed_at'
        & $scriptPath -Checkpoint 'op' -Event 'gate-done' -Detail 'gate green' -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        $task = Get-QcTask $queue 'op'
        Assert-QcEqual $task.notes 'gate green' 'checkpoint-omitted-notes' 'omitting -Notes keeps the saved notes'
        Assert-QcEqual $task.stage 'fixture_committed' 'checkpoint-omitted-notes' 'omitting -Stage keeps the stage'
        Assert-QcEqual (@($task.progress).Count) 2 'checkpoint-omitted-notes' 'both progress events are saved'
        Write-Host 'PASS checkpoint'
        Write-Host 'PASS checkpoint-omitted-notes'

        # --- grouped-closes -------------------------------------------------
        $closesQueue = Join-Path $testDir 'closes.json'
        Write-QcJson $closesQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{
                        id = 'group'; title = 'Group'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1
                        closes = @('ARC921-alpha-issue', 'ARC931-group-item', 'ARC922-beta-issue')
                    }
                )
            })
        & $scriptPath -ExcludeSubItem 'group' -ItemId 'ARC931-group-item' -Detail 'follow-up' -QueuePath $closesQueue | Out-Null
        $queue = Read-QcQueue $closesQueue
        $group = Get-QcTask $queue 'group'
        Assert-QcEqual (@($group.closes).Count) 2 'grouped-closes' '-ExcludeSubItem removes the named item from closes'
        Assert-QcEqual $group.closes[0] 'ARC921-alpha-issue' 'grouped-closes' 'the first remaining closes id is kept'
        Assert-QcEqual $group.closes[1] 'ARC922-beta-issue' 'grouped-closes' 'the second remaining closes id is kept'
        Assert-QcEqual $group.progress[0].event 'sub-item-excluded' 'grouped-closes' 'the exclusion appends a progress event'
        $threw = $false
        try { & $scriptPath -ExcludeSubItem 'group' -DefId 'ARC931-group-item' -QueuePath $closesQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'grouped-closes' 'excluding an id not in closes is refused'
        Write-Host 'PASS grouped-closes'

        # --- checkpoint-fixture-commit --------------------------------------
        $gitRepo = Join-Path $testDir 'gitrepo'
        New-Item -ItemType Directory -Path $gitRepo -Force | Out-Null
        & git -C $gitRepo init -q -b main 2>$null
        & git -C $gitRepo config user.name 'selftest'
        & git -C $gitRepo config user.email 'selftest@example.invalid'
        & git -C $gitRepo config core.autocrlf false
        Set-Content -LiteralPath (Join-Path $gitRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $gitRepo add -- base.txt
        & git -C $gitRepo commit -q -m 'base'
        $head = ((& git -C $gitRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $cpQueue = Join-Path $testDir 'checkpoint-git.json'
        Write-QcJson $cpQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'cp'; title = 'cp'; status = 'claimed'; stage = 'new'; attempts = 1; queue = 1; notes = '' }
                )
            })
        & $scriptPath -Checkpoint 'cp' -Event 'fixture-committed' -Detail 'fixture' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.progress[-1].commit $head 'checkpoint-fixture-commit' 'fixture-committed records commit = HEAD'
        & $scriptPath -Checkpoint 'cp' -Event 'fixture_committed' -Detail 'fixture' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.progress[-1].commit $head 'checkpoint-fixture-commit' 'fixture_committed records commit = HEAD'
        Write-Host 'PASS checkpoint-fixture-commit'

        # --- checkpoint-reviewer-start --------------------------------------
        & $scriptPath -Checkpoint 'cp' -Event 'reviewer-start' -Detail 'review' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.progress[-1].tip $head 'checkpoint-reviewer-start' 'reviewer-start records tip = HEAD'
        Assert-QcEqual $task.progress[-1].status '' 'checkpoint-reviewer-start' 'reviewer-start records an empty status when clean'
        Set-Content -LiteralPath (Join-Path $gitRepo 'dirty.txt') -Value 'dirty' -Encoding utf8
        & $scriptPath -Checkpoint 'cp' -Event 'reviewer-start' -Detail 'review' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.progress[-1].status '' 'checkpoint-reviewer-start' 'reviewer-start ignores untracked files'
        Remove-Item -LiteralPath (Join-Path $gitRepo 'dirty.txt') -Force
        Set-Content -LiteralPath (Join-Path $gitRepo 'base.txt') -Value 'changed' -Encoding utf8
        & $scriptPath -Checkpoint 'cp' -Event 'reviewer-start' -Detail 'review' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcTrue ([string]$task.progress[-1].status -match 'M base\.txt') 'checkpoint-reviewer-start' 'reviewer-start records a tracked change'
        & git -C $gitRepo checkout -- base.txt
        Write-Host 'PASS checkpoint-reviewer-start'

        # --- checkpoint-review-fix-done -------------------------------------
        & $scriptPath -Checkpoint 'cp' -Event 'review-fix-done' -Detail 'review fix' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.progress[-1].commit $head 'checkpoint-review-fix-done' 'review-fix-done records commit = HEAD'
        Write-Host 'PASS checkpoint-review-fix-done'

        # --- checkpoint-reviewed-needs-implemented --------------------------
        $bytes = Get-QcBytes $cpQueue
        $threw = $false
        try {
            & $scriptPath -Checkpoint 'cp' -Event 'reviewed' -Detail 'reviewed' -Stage 'reviewed' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        } catch { $threw = $true }
        Assert-QcTrue $threw 'checkpoint-reviewed-needs-implemented' 'reviewed is refused before implemented'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $cpQueue) $bytes) 'checkpoint-reviewed-needs-implemented' 'a refused reviewed checkpoint writes nothing'
        & $scriptPath -Checkpoint 'cp' -Event 'implemented' -Detail 'implementation committed' -Stage 'implemented' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.stage 'implemented' 'checkpoint-reviewed-needs-implemented' 'implemented is accepted'
        & $scriptPath -Checkpoint 'cp' -Event 'reviewed' -Detail 'reviewed' -Stage 'reviewed' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.stage 'reviewed' 'checkpoint-reviewed-needs-implemented' 'reviewed is accepted after implemented'
        & $scriptPath -Checkpoint 'cp' -Event 'reviewed' -Detail 'reviewed again' -Stage 'reviewed' -QueuePath $cpQueue -RepoRoot $gitRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $cpQueue) 'cp'
        Assert-QcEqual $task.stage 'reviewed' 'checkpoint-reviewed-needs-implemented' 'a repeated reviewed checkpoint is accepted'
        Write-Host 'PASS checkpoint-reviewed-needs-implemented'

        # --- checkpoint-non-git ---------------------------------------------
        $nonGit = Join-Path $testDir 'nongit'
        New-Item -ItemType Directory -Path $nonGit -Force | Out-Null
        $nonGitQueue = Join-Path $testDir 'checkpoint-nongit.json'
        Write-QcJson $nonGitQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'cp'; title = 'cp'; status = 'claimed'; stage = 'new'; attempts = 1; queue = 1; notes = '' }
                )
            })
        $bytes = Get-QcBytes $nonGitQueue
        $threw = $false
        try {
            & $scriptPath -Checkpoint 'cp' -Event 'fixture-committed' -Detail 'fixture' -QueuePath $nonGitQueue -RepoRoot $nonGit | Out-Null
        } catch { $threw = $true }
        Assert-QcTrue $threw 'checkpoint-non-git' 'a checkpoint in a non-git directory throws'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $nonGitQueue) $bytes) 'checkpoint-non-git' 'a failed checkpoint writes nothing'
        Write-Host 'PASS checkpoint-non-git'

        # --- block ----------------------------------------------------------
        & $scriptPath -Block 'op' -Reason 'waiting on a decision' -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        $task = Get-QcTask $queue 'op'
        Assert-QcEqual $task.status 'blocked' 'block' '-Block reaches the saved record'
        Assert-QcEqual $task.last_error 'operator block: waiting on a decision' 'block' 'the operator prefix is recorded'
        Assert-QcEqual $task.claimed_at $null 'block' '-Block clears the claim'
        Assert-QcTrue ((@($task.progress) | Where-Object { $_.event -eq 'blocked' }).Count -eq 1) 'block' '-Block saves the progress event'
        $bytes = Get-QcBytes $opQueue
        $threw = $false
        try { & $scriptPath -Block 'fin' -Reason 'x' -QueuePath $opQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'block' 'blocking a done task is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $opQueue) $bytes) 'block' 'a refused block writes nothing'
        Write-Host 'PASS block'

        # --- unblock --------------------------------------------------------
        & $scriptPath -Unblock 'op' -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        $task = Get-QcTask $queue 'op'
        Assert-QcEqual $task.status 'pending' 'unblock' '-Unblock clears an operator block'
        Assert-QcEqual $task.last_error $null 'unblock' '-Unblock leaves no last_error'
        Assert-QcEqual $task.attempts 0 'unblock' '-Unblock resets attempts'
        Write-Host 'PASS unblock'

        # --- done -----------------------------------------------------------
        & $scriptPath -Done 'op' -QueuePath $opQueue | Out-Null
        $queue = Read-QcQueue $opQueue
        $task = Get-QcTask $queue 'op'
        Assert-QcEqual $task.status 'done' 'done' '-Done reaches the saved record'
        Assert-QcEqual $task.stage 'merged' 'done' '-Done forces the merged stage'
        Assert-QcTrue ([bool]$task.finished_at) 'done' '-Done saves finished_at'
        Assert-QcTrue ((@($task.progress) | Where-Object { $_.event -eq 'done' }).Count -eq 1) 'done' '-Done saves the progress event'
        Write-Host 'PASS done'

        # --- done-mailbox-cleanup -------------------------------------------
        # Manual -Done and -Remove run the same per-task mailbox cleanup as the
        # runner's done path: the task folder goes, the queue stays intact.
        $cleanQueue = Join-Path $testDir 'cleanup.json'
        Write-QcJson $cleanQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'done-clean'; title = 'd'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1 },
                    [pscustomobject]@{ id = 'remove-clean'; title = 'r'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1 },
                    [pscustomobject]@{ id = 'keep-clean'; title = 'k'; status = 'pending'; stage = 'new'; attempts = 0; queue = 1 }
                )
            })
        $doneMailbox = Join-Path $testDir 'tasks\done-clean\msgs'
        $removeMailbox = Join-Path $testDir 'tasks\remove-clean\msgs'
        $keepMailbox = Join-Path $testDir 'tasks\keep-clean\msgs'
        foreach ($mb in @($doneMailbox, $removeMailbox, $keepMailbox)) {
            New-Item -ItemType Directory -Force -Path $mb | Out-Null
            Set-Content -LiteralPath (Join-Path $mb '0001-task-coder-spec-defect.md') -Value 'x' -Encoding utf8
        }
        $cleanQueueDir = Split-Path -Parent $cleanQueue
        & $scriptPath -Done 'done-clean' -QueuePath $cleanQueue | Out-Null
        Assert-QcTrue (-not (Test-Path -LiteralPath (Split-Path -Parent $doneMailbox))) 'done-mailbox-cleanup' '-Done removes the per-task mailbox folder'
        Assert-QcTrue (Test-Path -LiteralPath $cleanQueue) 'done-mailbox-cleanup' '-Done leaves the queue file intact'
        Assert-QcTrue (Test-Path -LiteralPath $cleanQueueDir) 'done-mailbox-cleanup' '-Done leaves the queue directory intact'
        Assert-QcTrue (Test-Path -LiteralPath $keepMailbox) 'done-mailbox-cleanup' '-Done removes only the completed task mailbox'
        $queue = Read-QcQueue $cleanQueue
        $doneTask = Get-QcTask $queue 'done-clean'
        Assert-QcEqual $doneTask.status 'done' 'done-mailbox-cleanup' '-Done still marks the task done'
        Write-Host 'PASS done-mailbox-cleanup'

        # --- remove-mailbox-cleanup -----------------------------------------
        & $scriptPath -Remove 'remove-clean' -QueuePath $cleanQueue | Out-Null
        Assert-QcTrue (-not (Test-Path -LiteralPath (Split-Path -Parent $removeMailbox))) 'remove-mailbox-cleanup' '-Remove removes the per-task mailbox folder'
        Assert-QcTrue (Test-Path -LiteralPath $cleanQueue) 'remove-mailbox-cleanup' '-Remove leaves the queue file intact'
        Assert-QcTrue (Test-Path -LiteralPath $cleanQueueDir) 'remove-mailbox-cleanup' '-Remove leaves the queue directory intact'
        Assert-QcTrue (Test-Path -LiteralPath $keepMailbox) 'remove-mailbox-cleanup' '-Remove removes only the removed task mailbox'
        $queue = Read-QcQueue $cleanQueue
        Assert-QcEqual $null (Get-QcTask $queue 'remove-clean') 'remove-mailbox-cleanup' '-Remove still drops the task record'
        Assert-QcTrue ($null -ne (Get-QcTask $queue 'done-clean')) 'remove-mailbox-cleanup' '-Remove keeps the other task records'
        Assert-QcTrue (Test-Path -LiteralPath (Split-Path -Parent $keepMailbox)) 'remove-mailbox-cleanup' 'the remaining task mailbox folder stays'
        Write-Host 'PASS remove-mailbox-cleanup'

        # --- remove-claimed-mailbox -----------------------------------------
        # A refused -Remove must leave both the queue file and the mailbox.
        $claimedMbQueue = Join-Path $testDir 'claimed-mb.json'
        Write-QcJson $claimedMbQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'claimed-mb'; title = 'c'; status = 'claimed'; stage = 'implemented'; attempts = 1; queue = 1 }
                )
            })
        $claimedMbMailbox = Join-Path $testDir 'tasks\claimed-mb\msgs'
        New-Item -ItemType Directory -Force -Path $claimedMbMailbox | Out-Null
        Set-Content -LiteralPath (Join-Path $claimedMbMailbox '0001-task-coder-spec-defect.md') -Value 'x' -Encoding utf8
        $bytes = Get-QcBytes $claimedMbQueue
        $threw = $false
        try { & $scriptPath -Remove 'claimed-mb' -QueuePath $claimedMbQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'remove-claimed-mailbox' 'removing a claimed task is still refused'
        Assert-QcTrue (Test-Path -LiteralPath (Split-Path -Parent $claimedMbMailbox)) 'remove-claimed-mailbox' 'a refused -Remove keeps the mailbox folder'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $claimedMbQueue) $bytes) 'remove-claimed-mailbox' 'a refused -Remove writes nothing'
        Write-Host 'PASS remove-claimed-mailbox'

        # --- unblock-status-guard -------------------------------------------
        $guardQueue = Join-Path $testDir 'unblock-guard.json'
        Write-QcJson $guardQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{ id = 'finished-one'; title = 'f'; status = 'done'; stage = 'merged'; attempts = 1; queue = 1; claimed_at = $null; claimed_by_pid = $null; last_error = $null },
                    [pscustomobject]@{ id = 'held-one'; title = 'h'; status = 'claimed'; stage = 'implemented'; attempts = 1; queue = 1; claimed_at = '2026-12-12T00:00:00Z'; claimed_by_pid = 4321; last_error = $null }
                )
            })
        $bytes = Get-QcBytes $guardQueue
        $threw = $false
        try { & $scriptPath -Unblock 'finished-one' -QueuePath $guardQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'unblock-status-guard' 'unblocking a done task is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $guardQueue) $bytes) 'unblock-status-guard' 'a refused unblock of a done task writes nothing'
        $threw = $false
        try { & $scriptPath -Unblock 'held-one' -QueuePath $guardQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'unblock-status-guard' 'unblocking a claimed task is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $guardQueue) $bytes) 'unblock-status-guard' 'a refused unblock of a claimed task writes nothing'
        Write-Host 'PASS unblock-status-guard'

        # --- mark-ready -----------------------------------------------------
        $threw = $false
        try { & $scriptPath -MarkReady 'finished-one' -QueuePath $guardQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'mark-ready' 'marking a done task ready is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $guardQueue) $bytes) 'mark-ready' 'a refused mark-ready of a done task writes nothing'
        $threw = $false
        try { & $scriptPath -MarkReady 'held-one' -QueuePath $guardQueue | Out-Null } catch { $threw = $true }
        Assert-QcTrue $threw 'mark-ready' 'marking a claimed task ready is refused'
        Assert-QcTrue (Test-QcBytesEqual (Get-QcBytes $guardQueue) $bytes) 'mark-ready' 'a refused mark-ready of a claimed task writes nothing'

        $mrRepo = Join-Path $testDir 'markready-repo'
        New-Item -ItemType Directory -Path $mrRepo -Force | Out-Null
        & git -C $mrRepo init -q -b main 2>$null
        & git -C $mrRepo config user.name 'selftest'
        & git -C $mrRepo config user.email 'selftest@example.invalid'
        & git -C $mrRepo config core.autocrlf false
        Set-Content -LiteralPath (Join-Path $mrRepo 'base.txt') -Value 'base' -Encoding utf8
        & git -C $mrRepo add -- base.txt
        & git -C $mrRepo commit -q -m 'base'
        & git -C $mrRepo checkout -q -b feat/mr
        Set-Content -LiteralPath (Join-Path $mrRepo 'fixture.txt') -Value 'fixture' -Encoding utf8
        & git -C $mrRepo add -- fixture.txt
        & git -C $mrRepo commit -q -m 'fixture commit'
        $oldFixture = ((& git -C $mrRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        Set-Content -LiteralPath (Join-Path $mrRepo 'impl.txt') -Value 'impl' -Encoding utf8
        & git -C $mrRepo add -- impl.txt
        & git -C $mrRepo commit -q -m 'implementation'
        $oldImpl = ((& git -C $mrRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $mrRepo checkout -q main
        Set-Content -LiteralPath (Join-Path $mrRepo 'main.txt') -Value 'main' -Encoding utf8
        & git -C $mrRepo add -- main.txt
        & git -C $mrRepo commit -q -m 'main advance'
        $mainTip = ((& git -C $mrRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $mrRepo update-ref refs/remotes/origin/main $mainTip
        & git -C $mrRepo checkout -q -b feat/mr-replay main
        & git -C $mrRepo cherry-pick $oldFixture $oldImpl 2>$null | Out-Null
        $newImpl = ((& git -C $mrRepo rev-parse HEAD) | Select-Object -First 1).Trim()
        $newFixture = ((& git -C $mrRepo rev-parse HEAD~1) | Select-Object -First 1).Trim()
        & git -C $mrRepo branch -f feat/mr feat/mr-replay
        & git -C $mrRepo checkout -q feat/mr
        $mrQueue = Join-Path $testDir 'markready.json'
        Write-QcJson $mrQueue ([pscustomobject]@{
                version = 1; updated_at = '2026-12-12T00:00:00Z'; tasks = @(
                    [pscustomobject]@{
                        id = 'mr'; title = 'mr'; status = 'blocked'; stage = 'implemented'; attempts = 3; queue = 1
                        branch = 'feat/mr'; claimed_at = $null; claimed_by_pid = $null
                        last_error = 'operator block: architect repair made no change'
                        failure_signature = 'fp-old'; failure_tip = $oldImpl; failure_kind = 'deterministic'
                        progress = @(
                            [pscustomobject]@{ at = 't'; event = 'fixture-committed'; detail = 'fixture'; commit = $oldFixture },
                            [pscustomobject]@{ at = 't'; event = 'reviewer-start'; detail = 'review'; tip = $oldImpl; status = '' },
                            [pscustomobject]@{ at = 't'; event = 'architect-repair'; detail = 'architect repair 1/3: checks failed' }
                        )
                    }
                )
            })
        & $scriptPath -MarkReady 'mr' -Detail 'operator: replayed onto main; gate pass' -QueuePath $mrQueue -RepoRoot $mrRepo | Out-Null
        $task = Get-QcTask (Read-QcQueue $mrQueue) 'mr'
        Assert-QcEqual $task.status 'pending' 'mark-ready' '-MarkReady returns the task to pending'
        Assert-QcEqual $task.stage 'reviewed' 'mark-ready' '-MarkReady sets stage reviewed for delivery'
        Assert-QcEqual $task.attempts 0 'mark-ready' '-MarkReady resets attempts'
        Assert-QcEqual $task.last_error $null 'mark-ready' '-MarkReady clears last_error'
        Assert-QcEqual $task.progress[-1].event 'operator-fixed' 'mark-ready' 'the operator-fixed event is recorded'
        Assert-QcEqual $task.progress[-1].commit $newImpl 'mark-ready' 'the event records the branch tip'
        Assert-QcEqual $task.progress[-1].detail 'operator: replayed onto main; gate pass' 'mark-ready' 'the detail is recorded'
        $fixtureEvent = @($task.progress | Where-Object { $_.event -eq 'fixture-committed' })[0]
        Assert-QcEqual $fixtureEvent.commit $newFixture 'mark-ready' 'the fixture commit is re-recorded to its replay'
        $reviewerEvent = @($task.progress | Where-Object { $_.event -eq 'reviewer-start' })[0]
        Assert-QcEqual $reviewerEvent.tip $newImpl 'mark-ready' 'the reviewer-start tip is re-recorded to the replay'
        Assert-QcTrue (-not $task.PSObject.Properties['failure_signature']) 'mark-ready' 'the stale failure signature is cleared'
        Write-Host 'PASS mark-ready'
    } finally {
        if (Test-Path -LiteralPath $testDir) { Remove-Item -Recurse -Force $testDir }
    }
    Write-Host 'all queue-control self-tests passed'
}

function Get-CheckpointExtra([string]$EventName) {
    if ([string]::IsNullOrWhiteSpace($EventName)) { return $null }
    $isFixture = $EventName -in @('fixture-committed', 'fixture_committed')
    $isReviewFixDone = $EventName -eq 'review-fix-done'
    $isReviewer = $EventName -eq 'reviewer-start'
    if (-not $isFixture -and -not $isReviewFixDone -and -not $isReviewer) { return $null }
    $headOutput = @(& git -C $script:RepoRoot rev-parse HEAD 2>$null)
    if ($LASTEXITCODE -ne 0) { throw "checkpoint: git rev-parse HEAD failed in $script:RepoRoot" }
    $tip = @($headOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($tip)) { throw "checkpoint: git rev-parse HEAD returned no commit in $script:RepoRoot" }
    if ($isFixture -or $isReviewFixDone) { return @{ commit = $tip } }
    $statusOutput = @(& git -C $script:RepoRoot status --porcelain --untracked-files=no 2>$null)
    if ($LASTEXITCODE -ne 0) { throw "checkpoint: git status --porcelain failed in $script:RepoRoot" }
    $statusText = (@($statusOutput | ForEach-Object { [string]$_ }) -join "`n")
    $statusText = ($statusText -replace "`r`n", "`n").TrimEnd("`n")
    return @{ tip = $tip; status = $statusText }
}

function Invoke-QueueControl {
    if ($SelfTest) {
        try {
            Invoke-QueueControlSelfTests
            exit 0
        } catch {
            Write-Host $_.Exception.Message
            exit 1
        }
    }

    if ($script:QueueNumberSet) { Assert-QueueNumber $QueueNumber }

    if ($ApplyProposal) {
        Invoke-ApplyProposalToQueue $ApplyProposal
        return
    }

    if ($AddTask) {
        Initialize-QueueFile
        $record = $null
        try {
            $record = Get-Content -LiteralPath $AddTask -Raw | ConvertFrom-Json
        } catch {
            throw "Could not read -AddTask JSON from '$AddTask': $($_.Exception.Message)"
        }
        # The operator override records the task but does not make it runnable;
        # the runner's pre-claim guard still blocks the .claude/ deliverable.
        if ($AllowSensitiveDeliverable -and (Get-QcSensitiveReason $record)) {
            $record | Add-Member -NotePropertyName sensitive_deliverable -NotePropertyValue $true -Force
        }
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $added = Add-QueueTaskRecord $queue $record -AllowSensitiveDeliverable:$AllowSensitiveDeliverable
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host ("added {0} to lane {1} - {2}/{3} in {4}" -f `
                $added.id, (Get-TaskLane $added), $added.status, $added.stage, $QueuePath)
        return
    }

    if ($Unblock) {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $Unblock
            if (-not $task) { throw "No task with id '$Unblock'." }
            if ($task.status -eq 'done') {
                throw "Task '$Unblock' is done and cannot be unblocked."
            }
            if ($task.status -eq 'claimed') {
                throw "Task '$Unblock' is claimed (attempt $($task.attempts)); wait for the runner to release it before unblocking it."
            }
            $task.status = 'pending'
            $task.attempts = 0
            $task.claimed_at = $null
            $task.claimed_by_pid = $null
            $task.last_error = $null
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host "unblocked $Unblock"
        return
    }

    if ($MarkReady) {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $MarkReady
            if (-not $task) { throw "No task with id '$MarkReady'." }
            if ($task.status -eq 'done') {
                throw "Task '$MarkReady' is done and cannot be marked ready."
            }
            if ($task.status -eq 'claimed') {
                throw "Task '$MarkReady' is claimed (attempt $($task.attempts)); wait for the runner to release it before marking it ready."
            }
            if ([string]$task.stage -notin @('implemented', 'reviewed', 'pr_open')) {
                throw "Task '$MarkReady' is at stage '$($task.stage)'; -MarkReady needs implemented, reviewed, or pr_open."
            }
            $branch = if ($task.PSObject.Properties['branch']) { ([string]$task.branch).Trim() } else { '' }
            if (-not $branch) { throw "Task '$MarkReady' has no branch." }
            # Refresh origin/main so the replay map sees the current base; an
            # offline fetch is not fatal (the local ref is used).
            try { [void](& git -C $script:RepoRoot fetch --quiet origin 2>$null) } catch { }
            $tip = Get-TaskBranchTip $branch
            if ([string]::IsNullOrWhiteSpace($tip)) {
                throw "Task '$MarkReady' branch '$branch' has no resolvable tip."
            }
            # An operator replay rewrites the recorded fixture/reviewer SHAs.
            # Re-record them by subject so the delivery guards accept the tip;
            # an ambiguous or missing match stays stale and fails closed.
            $map = Get-TaskReplayCommitMap $task $tip
            if ($map.Count -gt 0) { [void](Update-TaskReplayRecords $task $map $tip) }
            $task.status = 'pending'
            $task.stage = 'reviewed'
            $task.attempts = 0
            $task.claimed_at = $null
            $task.claimed_by_pid = $null
            $task.last_error = $null
            Clear-FailureFields $task
            $detail = if ($Detail) { $Detail } else { 'operator: branch fixed outside the queue; ready for delivery' }
            Add-TaskProgressEvent $task 'operator-fixed' $detail @{ commit = $tip }
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host "marked ready $MarkReady"
        return
    }

    if ($Block) {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $Block
            if (-not $task) { throw "No task with id '$Block'." }
            Set-TaskBlocked -Task $task -Reason $Reason
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host ("blocked {0}: {1}" -f $Block, $Reason)
        return
    }

    if ($Done) {
        $now = Get-UtcNow
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $Done
            if (-not $task) { throw "No task with id '$Done'." }
            Set-TaskDone -Task $task -Now $now
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        try {
            Clear-TaskMailbox ([string]$Done)
        } catch {
            $mailboxCleanupError = 'mailbox cleanup failed for {0}: {1}' -f $Done, $_.Exception.Message
            Write-Warning $mailboxCleanupError
            try {
                $lock = Enter-QueueLock
                try {
                    $queue = Read-Queue
                    $task = Find-Task $queue $Done
                    if ($task) {
                        Add-TaskProgressEvent $task 'mailbox-cleanup-failed' $mailboxCleanupError
                        Save-Queue $queue
                    }
                } finally {
                    $lock.Dispose()
                }
            } catch {
                Write-Warning ('mailbox cleanup failure was not recorded for {0}: {1}' -f $Done, $_.Exception.Message)
            }
        }
        Write-Host "done $Done"
        return
    }

    if ($Remove) {
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $Remove
            if (-not $task) { throw "No task with id '$Remove'." }
            if ($task.status -eq 'claimed') {
                throw "Task '$Remove' is claimed (attempt $($task.attempts)); wait for the runner to release it before removing."
            }
            $removedStatus = [string]$task.status
            $removedStage = [string]$task.stage
            $queue.tasks = @(Get-Tasks $queue | Where-Object { $_.id -ne $Remove })
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        try {
            Clear-TaskMailbox ([string]$Remove)
        } catch {
            Write-Warning ('mailbox cleanup failed for {0}: {1}' -f $Remove, $_.Exception.Message)
        }
        Write-Host ('removed {0} (was {1}/{2})' -f $Remove, $removedStatus, $removedStage)
        return
    }

    if ($SetLane) {
        if (-not $script:QueueNumberSet) {
            throw '-QueueNumber 1 or 2 is required with -SetLane.'
        }
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $SetLane
            if (-not $task) { throw "No task with id '$SetLane'." }
            $old = if ($task.PSObject.Properties['queue'] -and $null -ne $task.queue) { [string]$task.queue } else { '1 (absent)' }
            if ($task.PSObject.Properties['queue']) {
                $task.queue = $QueueNumber
            } else {
                $task | Add-Member -NotePropertyName queue -NotePropertyValue $QueueNumber -Force
            }
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host ("{0}: queue {1} -> {2}" -f $task.id, $old, $QueueNumber)
        return
    }

    if ($ExcludeSubItem) {
        if (-not $DefId) { throw '-DefId (or -ItemId) is required with -ExcludeSubItem.' }
        $def = $DefId.Trim()
        $remaining = @()
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $ExcludeSubItem
            if (-not $task) { throw "No task with id '$ExcludeSubItem'." }
            if ($task.status -eq 'done') {
                throw "Task '$ExcludeSubItem' is done; a closed task cannot exclude a sub-item."
            }
            $closes = @(Get-QueueTaskCloses $task)
            if ($closes -notcontains $def) {
                throw "Task '$ExcludeSubItem' does not list '$def' in closes."
            }
            $remaining = @($closes | Where-Object { $_ -ne $def })
            $task | Add-Member -NotePropertyName closes -NotePropertyValue @($remaining) -Force
            $detail = if ($Detail) { "excluded {0}: {1}" -f $def, $Detail } else { "excluded {0}" -f $def }
            Add-TaskProgressEvent $task 'sub-item-excluded' $detail
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host ("excluded {0} from {1} (remaining closes: {2})" -f $def, $ExcludeSubItem, $(if ($remaining.Count -gt 0) { $remaining -join ', ' } else { '(none)' }))
        return
    }

    if ($Checkpoint) {
        $now = Get-UtcNow
        $extra = Get-CheckpointExtra $Event
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $task = Find-Task $queue $Checkpoint
            if (-not $task) { throw "No task with id '$Checkpoint'." }
            # The runner opens the PR early only at stage 'implemented'. A task
            # that jumps from fixture_committed to reviewed never pushes its
            # branch during review; require the implemented checkpoint first.
            if ($Stage -eq 'reviewed' -and [string]$task.stage -notin @('implemented', 'reviewed', 'pr_open')) {
                throw "Task '$Checkpoint' is at stage '$($task.stage)'; checkpoint stage 'implemented' before 'reviewed' so the runner opens the PR early."
            }
            Set-TaskCheckpoint -Task $task -Now $now -Event $Event -Detail $Detail -Stage $Stage `
                -Notes $Notes -SetNotes ($null -ne $Notes) -Extra $extra
            Save-Queue $queue
        } finally {
            $lock.Dispose()
        }
        Write-Host ("{0} - {1} - stage {2} - claimed_at {3}" -f $task.id, $task.status, $task.stage, $task.claimed_at)
        return
    }

    throw 'queue-control needs one mode: -AddTask, -ApplyProposal, -Remove, -SetLane, -Block, -Unblock, -MarkReady, -Done, -ExcludeSubItem, -Checkpoint, or -SelfTest.'
}

if ($MyInvocation.InvocationName -ne '.') { Invoke-QueueControl }
