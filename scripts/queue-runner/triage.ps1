
# Substring marker matching is not enough: "not a spec/baseline/protocol
# conflict" must not count as a substantive conflict. Treat a marker whose
# preceding clause is negated, including by a contraction such as "cannot" or
# "doesn't", as neutral.
function Test-SubstantiveMarker([string]$Text, [string]$Marker) {
    if (-not $Text -or -not $Marker) { return $false }
    $index = $Text.IndexOf($Marker, [System.StringComparison]::OrdinalIgnoreCase)
    while ($index -ge 0) {
        $start = [Math]::Max(0, $index - 40)
        $prefix = $Text.Substring($start, $index - $start)
        if (-not (Test-NegatedPrefix $prefix)) {
            return $true
        }
        $index = $Text.IndexOf($Marker, $index + $Marker.Length, [System.StringComparison]::OrdinalIgnoreCase)
    }
    return $false
}

function Get-ArchitectRepairFingerprints($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return @() }
    @($Task.progress |
        Where-Object { [string]$_.event -eq 'architect-repair' -and $_.PSObject.Properties['fingerprint'] -and $_.fingerprint } |
        ForEach-Object { [string]$_.fingerprint } |
        Sort-Object -Unique)
}

# Run git and decode its stdout as UTF-8 explicitly. A hidden or redirected
# child process has an OEM console code page, and PowerShell would otherwise
# decode git's UTF-8 stdout with it, mangling non-ASCII paths. Returns the
# stdout text, or $null when git exits non-zero. With -AllowNonZero the stdout
# is returned even on a non-zero exit (for example merge-tree's conflict exit
# 1), and -ExitCode receives the process exit code.
function Get-GitUtf8Text([string]$RepoRoot, [string[]]$Arguments, [switch]$AllowNonZero, [ref]$ExitCode) {
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = 'git'
    foreach ($argument in @('-C', $RepoRoot) + @($Arguments)) {
        $psi.ArgumentList.Add([string]$argument)
    }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.StandardOutputEncoding = [System.Text.UTF8Encoding]::new($false)
    $psi.CreateNoWindow = $true
    $process = [System.Diagnostics.Process]::Start($psi)
    $stdout = $process.StandardOutput.ReadToEndAsync()
    $stderr = $process.StandardError.ReadToEndAsync()
    $process.WaitForExit()
    [void]$stderr.GetAwaiter().GetResult()
    if ($null -ne $ExitCode) { $ExitCode.Value = $process.ExitCode }
    if ($process.ExitCode -ne 0 -and -not $AllowNonZero) { return $null }
    return $stdout.GetAwaiter().GetResult()
}

# Paths changed by the fix commit itself, excluding paths a merge of
# origin/main brought in unchanged. A triage fix may merge-forward the base
# and then commit the fix on top, so the merge commit is not necessarily the
# tip; find the newest merge commit on the first-parent chain in
# OldTip..Commit. The upstream paths the merge carries are not the fix's own
# changes. A merge resolution that deletes an upstream path (or keeps a path
# upstream deleted) is invisible in diff OldTip..Commit, so paths changed
# between the merged parent and the commit that are also upstream are
# candidates too.
function Get-TriageFixOwnPaths([string]$OldTip, [string]$Commit, [string[]]$ChangedPaths) {
    $paths = @($ChangedPaths | ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
    $mergeCommit = @(& git -C $script:RepoRoot rev-list --merges --first-parent ("{0}..{1}" -f $OldTip, $Commit) 2>$null |
        ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if (-not $mergeCommit) { return $paths }
    $parentsLine = @(& git -C $script:RepoRoot rev-list --parents -n 1 $mergeCommit 2>$null |
        ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if (-not $parentsLine) { return $paths }
    $tokens = @($parentsLine -split '\s+' | Where-Object { $_ })
    $parents = @($tokens | Select-Object -Skip 1)
    if ($parents.Count -lt 2) { return $paths }
    # The first parent is the task branch's old tip; only another parent that
    # is origin/main or an ancestor of it is the merged upstream base. A parent
    # ahead of origin/main is not upstream: its paths stay the fix's own.
    $mainParent = ''
    foreach ($parent in @($parents | Select-Object -Skip 1)) {
        & git -C $script:RepoRoot merge-base --is-ancestor $parent origin/main 2>$null
        if ($LASTEXITCODE -eq 0) { $mainParent = $parent; break }
    }
    if (-not $mainParent) { return $paths }
    $mergeBase = [string](& git -C $script:RepoRoot merge-base $OldTip $mainParent 2>$null | Select-Object -First 1)
    if (-not $mergeBase) { return $paths }
    $mergeBase = $mergeBase.Trim()
    $rawUpstream = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $mergeBase, $mainParent))
    # Fail closed: a diff that cannot be read excludes nothing.
    if ($null -eq $rawUpstream) { return $paths }
    $upstream = @(([string]$rawUpstream) -split "`0" |
        ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
    $upstreamSet = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    foreach ($upstreamPath in $upstream) { [void]$upstreamSet.Add($upstreamPath) }
    $rawMergeChanged = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $mainParent, $Commit))
    # Fail closed: if the merge-changed diff cannot be read, treat every
    # upstream path as the fix's own so a merge-resolution deletion is checked.
    if ($null -eq $rawMergeChanged) {
        return @($paths + $upstream | Select-Object -Unique)
    }
    $mergeChanged = @(([string]$rawMergeChanged) -split "`0" |
        ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
    $candidates = [System.Collections.Generic.List[string]]::new()
    $seen = [System.Collections.Generic.HashSet[string]]::new([System.StringComparer]::Ordinal)
    foreach ($path in $paths) {
        if ($seen.Add($path)) { $candidates.Add($path) }
    }
    foreach ($path in $mergeChanged) {
        if ($upstreamSet.Contains($path) -and $seen.Add($path)) { $candidates.Add($path) }
    }
    # Compare against the current origin/main tip, not just the merged parent:
    # merging an old ancestor of origin/main must not hide a path that
    # origin/main has since deleted. Without origin/main every candidate is
    # the fix's own.
    $hasOriginMain = $false
    & git -C $script:RepoRoot rev-parse --verify --quiet origin/main 2>$null | Out-Null
    if ($LASTEXITCODE -eq 0) { $hasOriginMain = $true }
    $own = [System.Collections.Generic.List[string]]::new()
    foreach ($path in $candidates) {
        if ($hasOriginMain -and $upstreamSet.Contains($path)) {
            # Exclude only when the full tree entry (content and mode) is
            # identical to the current origin/main tip. A mode-only change,
            # addition, deletion, or a path origin/main no longer has is the
            # fix's own path.
            & git -C $script:RepoRoot --literal-pathspecs diff --quiet origin/main $Commit -- $path 2>$null
            if ($LASTEXITCODE -eq 0) { continue }
        }
        $own.Add($path)
    }
    return @($own)
}

# True when NewTip is a commit-message-only amend of OldTip: same tree, same
# single parent, and a different message. The runner accepts this as a triage
# fix so a missing Fixture-Revision trailer on the tip commit can be added
# without rewriting history or touching the tree.
function Test-TipCommitAmend([string]$OldTip, [string]$NewTip) {
    if (-not $OldTip -or -not $NewTip -or $OldTip -eq $NewTip) { return $false }
    $oldTree = [string](& git -C $script:RepoRoot rev-parse --verify --quiet "$OldTip^{tree}" 2>$null)
    $newTree = [string](& git -C $script:RepoRoot rev-parse --verify --quiet "$NewTip^{tree}" 2>$null)
    if (-not $oldTree -or -not $newTree -or $oldTree.Trim() -ne $newTree.Trim()) { return $false }
    $oldLine = @(& git -C $script:RepoRoot rev-list --parents -n 1 $OldTip 2>$null |
        ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    $newLine = @(& git -C $script:RepoRoot rev-list --parents -n 1 $NewTip 2>$null |
        ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if (-not $oldLine -or -not $newLine) { return $false }
    $oldTokens = @($oldLine -split '\s+' | Where-Object { $_ })
    $newTokens = @($newLine -split '\s+' | Where-Object { $_ })
    if ($oldTokens.Count -ne 2 -or $newTokens.Count -ne 2) { return $false }
    if ($oldTokens[1] -ne $newTokens[1]) { return $false }
    $oldMessage = @(& git -C $script:RepoRoot log -1 --format=%B $OldTip 2>$null) -join "`n"
    $newMessage = @(& git -C $script:RepoRoot log -1 --format=%B $NewTip 2>$null) -join "`n"
    return ($oldMessage -ne $newMessage)
}

# Re-record progress SHAs that pointed at the pre-amend tip. A pure
# commit-message amend of the tip changes its SHA; the fixture-freeze and
# reviewer-tree guards read the recorded fixture/review-fix/reviewer-start
# SHAs, so they must follow the amend or the next delivery fails closed.
function Update-TaskAmendRecords($Task, [string]$OldTip, [string]$NewTip) {
    if ($null -eq $Task -or -not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    if (-not $OldTip -or -not $NewTip -or $OldTip -eq $NewTip) { return $false }
    $changed = $false
    foreach ($entry in @($Task.progress)) {
        if ($null -eq $entry) { continue }
        $eventName = if ($entry.PSObject.Properties['event'] -and $null -ne $entry.event) { ([string]$entry.event).Trim() } else { '' }
        if ($eventName -in @('fixture-committed', 'fixture_committed', 'review-fix-done', 'triage-fix', 'pr-link')) {
            if ($entry.PSObject.Properties['commit'] -and ([string]$entry.commit).Trim() -eq $OldTip) {
                $entry.commit = $NewTip
                $changed = $true
            }
        } elseif ($eventName -eq 'reviewer-start') {
            if ($entry.PSObject.Properties['tip'] -and ([string]$entry.tip).Trim() -eq $OldTip) {
                $entry.tip = $NewTip
                $changed = $true
            }
        }
    }
    return $changed
}

# Empty string means the triage `fix` is acceptable; otherwise a one-line
# refusal. The runner does not trust the child's word: it verifies that the
# commit exists, is the branch tip, advanced the branch, left a clean tree,
# and touched no forbidden path. The runner then runs the full gate itself.
# A pure commit-message amend of the tip (same tree and parent) is accepted
# even though it does not descend from the pre-triage tip and changes no
# files; the tree is unchanged, so the forbidden-path check has nothing to
# inspect.
function Get-TriageFixRefusal($Task, $Verdict, [string]$OldTip, [string]$NewTip, [string[]]$ChangedPaths, [bool]$TreeClean, [bool]$CommitExists, [bool]$OldTipIsAncestor = $true, [bool]$HeadOnTaskBranch = $true, [string[]]$FixPaths = $null, [bool]$IsTipAmend = $false) {
    if ([string]$Task.stage -notin @('reviewed', 'pr_open')) {
        return ('not a delivery-stage block (stage {0})' -f $Task.stage)
    }
    $commit = if ($Verdict -and $Verdict.PSObject.Properties['Commit']) { [string]$Verdict.Commit } else { '' }
    if (-not $commit) { return 'fix verdict has no commit' }
    if (-not $CommitExists) { return ('fix commit {0} does not exist' -f $commit) }
    if (-not $OldTip) { return 'the pre-triage tip is unknown; cannot verify the fix' }
    if (-not $NewTip) { return 'the task branch has no tip after the fix' }
    if ($NewTip -eq $OldTip) { return ('the fix commit is the pre-triage tip {0}; nothing changed' -f $OldTip) }
    if ($NewTip -ne $commit) { return ('the task branch tip {0} is not the fix commit {1}' -f $NewTip, $commit) }
    if (-not $OldTipIsAncestor -and -not $IsTipAmend) { return 'the fix does not descend from the pre-triage tip' }
    if (-not $HeadOnTaskBranch) { return 'the worktree is not on the task branch' }
    if (-not $TreeClean) { return 'the working tree is not clean after the fix' }
    # A merge of origin/main brings in upstream paths unchanged; only the
    # fix's own changes are checked against the forbidden-path and scripts/
    # rules. An empty FixPaths means a pure merge of origin/main. Refuse only
    # when there is no change at all: a merge-resolution delete has an empty
    # net diff but a non-empty FixPaths, and a pure merge has a non-empty net
    # diff but an empty FixPaths. A pure commit-message amend of the tip
    # changes no files by design; its tree is identical to the pre-triage tip.
    $checkPaths = if ($null -ne $FixPaths) { @($FixPaths) } else { @($ChangedPaths) }
    if (-not $IsTipAmend -and (-not $ChangedPaths -or $ChangedPaths.Count -eq 0) -and (-not $checkPaths -or $checkPaths.Count -eq 0)) {
        return 'the fix changed no files'
    }
    # The gate result is verified by the runner on the committed tip, not
    # trusted from the child.
    $forbidden = @('.claude/', 'test-data/expected/', 'docs/test-specs/', 'proto/', 'docs/security-review.md')
    $taskTouches = @(Get-TaskTouches $Task)
    foreach ($path in $checkPaths) {
        $normalized = ([string]$path) -replace '\\', '/'
        # Workflow changes belong to the architect/coder repair route, not the
        # triage first responder.
        if ($normalized.StartsWith('.github/workflows/', [StringComparison]::OrdinalIgnoreCase)) {
            return ('fix touches a forbidden path: {0}; return repair so the architect handles workflow changes' -f $path)
        }
        foreach ($prefix in $forbidden) {
            if ($normalized -eq $prefix.TrimEnd('/') -or $normalized.StartsWith($prefix, [StringComparison]::OrdinalIgnoreCase)) {
                return ('fix touches a forbidden path: {0}' -f $path)
            }
        }
        # A tooling task may declare a scripts/ path in touches; a normal
        # task may not silently edit scripts/.
        if ($normalized.StartsWith('scripts/', [StringComparison]::OrdinalIgnoreCase)) {
            $declared = $false
            foreach ($touch in $taskTouches) {
                if (Test-PathPrefixOverlap $normalized $touch) { $declared = $true; break }
            }
            if (-not $declared) {
                return ('fix touches a scripts/ path outside the task touches: {0}' -f $path)
            }
        }
    }
    ''
}

# Blocked-task recovery: a triage verdict decides whether a blocked task is
# fixed, retried, stays blocked, or is deferred. An escalation never stops the
# lane.

function Test-LastProgressTriage($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    $entries = @($Task.progress)
    if ($entries.Count -eq 0) { return $false }
    $last = $entries[$entries.Count - 1]
    ([string]$last.event) -eq 'triage'
}

function Test-TaskNeedsTriage($Task) {
    if ([string]$Task.status -ne 'blocked') { return $false }
    # An operator block is never triaged; only -Unblock clears it.
    if ([string]$Task.last_error -match '^operator block:') { return $false }
    -not (Test-LastProgressTriage $Task)
}

# True when a running triage child should be stopped: the task was removed,
# left blocked, or was settled by another verdict or an operator while the
# child ran. Its verdict would be dropped anyway.
function Test-TriageChildAborted($Task) {
    -not (Test-TaskNeedsTriage $Task)
}

# When an operator already settled the branch with -MarkReady and the branch
# tip has since moved (for example a triage child merged origin/main before
# the operator's mark-ready), the task is blocked again with the operator-fixed
# commit as an ancestor of the tip. Return the one-line instruction to re-run
# -MarkReady with the current tip instead of spawning another child; empty
# string means no operator settlement applies.
function Get-TriageOperatorSettlement($Task) {
    if (-not $Task -or -not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return '' }
    if ([string]$Task.last_error -notmatch '^reviewer tree changed during review:') { return '' }
    $entries = @($Task.progress)
    $last = $null
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$entries[$i].event -eq 'operator-fixed') { $last = $entries[$i]; break }
    }
    if (-not $last) { return '' }
    $commit = if ($last.PSObject.Properties['commit']) { ([string]$last.commit).Trim() } else { '' }
    if (-not $commit) { return '' }
    $branch = if ($Task.PSObject.Properties['branch']) { [string]$Task.branch } else { '' }
    $tip = Get-TaskBranchTip $branch
    if (-not $tip -or $tip -eq $commit) { return '' }
    & git -C $script:RepoRoot merge-base --is-ancestor $commit $tip 2>$null
    if ($LASTEXITCODE -ne 0) { return '' }
    $shortCommit = $commit.Substring(0, [Math]::Min(12, $commit.Length))
    $shortTip = $tip.Substring(0, [Math]::Min(12, $tip.Length))
    return ('operator-fixed commit {0} is an ancestor of tip {1}; re-run -MarkReady {2} with the current tip' -f $shortCommit, $shortTip, $Task.id)
}

function Get-TriageRetryCount($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return 0 }
    @($Task.progress | Where-Object {
            ([string]$_.event -eq 'triage') -and (([string]$_.detail) -match '^triage retry')
        }).Count
}

# Trailing invalid verdicts. Two in a row settle the task so an invalid child
# cannot respawn on every idle poll.
function Get-ConsecutiveInvalidTriageCount($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return 0 }
    $entries = @($Task.progress)
    $count = 0
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        if ([string]$entries[$i].event -ne 'triage-invalid') { break }
        $count++
    }
    $count
}

# Architect repairs are counted only from `architect-repair` events. A
# `pr-repair`, `pr-conflict`, or `conflict_repair_attempts` write is delivery
# conflict repair and never spends this budget.
function Get-ArchitectRepairCount($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return 0 }
    @($Task.progress | Where-Object { [string]$_.event -eq 'architect-repair' }).Count
}

# Tooling repairs are counted only from `tooling-fix-queued` events on the
# blocked task. The fix task itself is the repair.
function Get-ToolingRepairCount($Task) {
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return 0 }
    @($Task.progress | Where-Object { [string]$_.event -eq 'tooling-fix-queued' }).Count
}

# Empty string means a tooling fix is allowed; otherwise a one-line refusal.
# Only a delivery-stage block with budget left, no substantive spec/baseline/
# protocol evidence, and no change to the dismissal policy qualifies.
function Get-ToolingRepairRefusal($Task, $Verdict) {
    if ([string]$Task.stage -notin @('reviewed', 'pr_open')) {
        return ('not a delivery-stage block (stage {0})' -f $Task.stage)
    }
    # A tooling fix that itself fails delivery must not queue another one.
    if ($Task.PSObject.Properties['tooling_fix_for'] -and $Task.tooling_fix_for) {
        return ('the task is itself a tooling fix for {0}' -f $Task.tooling_fix_for)
    }
    $prior = Get-ToolingRepairCount $Task
    if ($prior -ge $script:ToolingRepairLimit) {
        return ('tooling repair budget spent ({0}/{1})' -f $prior, $script:ToolingRepairLimit)
    }
    $texts = @()
    if ($Task.last_error) { $texts += [string]$Task.last_error }
    if ($Verdict) {
        if ($Verdict.PSObject.Properties['Reason'] -and $Verdict.Reason) { $texts += [string]$Verdict.Reason }
        if ($Verdict.PSObject.Properties['Evidence'] -and $Verdict.Evidence) { $texts += [string]$Verdict.Evidence }
    }
    # A verdict that echoes the task's own title is not evidence that the
    # defect is substantive: a task about the CodeQL dismissal policy can be
    # blocked by an unrelated runner crash. Strip the title before scanning so
    # the task subject does not trip a marker.
    $title = if ($Task.PSObject.Properties['title'] -and $Task.title) { ([string]$Task.title).Trim() } else { '' }
    if ($title) {
        $texts = @($texts | ForEach-Object { ([string]$_) -replace [regex]::Escape($title), '' })
    }
    # Marker matching ignores a marker inside a negated clause, mirroring
    # Get-ArchitectRepairRefusal: "not a test-data/expected/ change" is neutral.
    # Each evidence field is evaluated on its own: a negation in one field
    # must not neutralize a real marker in another.
    foreach ($marker in @(
            'test-data/expected/', 'function-baselines.json', 'query-baselines.json',
            'docs/test-specs/', 'proto/', 'CodeQL dismissal', 'standing approval')) {
        foreach ($text in $texts) {
            if (Test-SubstantiveMarker $text $marker) {
                return ('substantive item in the evidence: {0}' -f $marker)
            }
        }
    }
    ''
}

function Get-ToolingFixSlug([string]$TaskId) {
    $slug = ($TaskId.ToLowerInvariant() -replace '[^a-z0-9]+', '-').Trim('-')
    if (-not $slug) { return 'task' }
    if ($slug.Length -gt 40) { $slug = $slug.Substring(0, 40).Trim('-') }
    $slug
}

# Builds the fix/ task that a `tooling` verdict appends to the queue. It carries
# tooling_fix_for, so delivery resets the blocked task once the fix merges.
function New-ToolingFixTask($BlockedTask, $Verdict, [int]$Lane) {
    $n = (Get-ToolingRepairCount $BlockedTask) + 1
    $slug = Get-ToolingFixSlug ([string]$BlockedTask.id)
    $errorText = [string]$BlockedTask.last_error
    $evidence = if ($Verdict -and $Verdict.PSObject.Properties['Evidence'] -and $Verdict.Evidence) { [string]$Verdict.Evidence } else { '(none)' }
    $goal = @"
The queue runner failed while delivering task '$($BlockedTask.id)' with:
$errorText

Triage evidence: $evidence

This is tooling, not an ODBC function: skip the tester and fixture stages.
Fix the mechanical defect, add a regression self-test, run the self-tests and
the gate, then checkpoint reviewed.

Scope:
- Change only scripts/ (the queue runner and its helpers) and docs.
- Add or extend a regression case under .\scripts\queue-runner.ps1 -SelfTestTooling
  (or -SelfTestTriage when the defect is in triage routing).
- Run the matching self-tests and .\scripts\gate.ps1.
- Do not change ODBC behavior, tests, expectations, test-data/expected/,
  tools/sqlserver-baseline/, docs/test-specs/, proto/, sdk/, samples/, or
  test-harness/.
- Do not change the gate, the CodeQL dismissal policy, its allowlist, or the
  standing approval text. If the fix needs any of those, stop and report the
  conflict instead of implementing it.
"@
    [pscustomobject]@{
        id              = ('tooling-fix-{0}-{1}' -f $slug, $n)
        title           = ('Tooling: repair the queue runner failure blocking {0}' -f $BlockedTask.id)
        phase           = 0
        goal            = $goal
        reference_url   = ''
        spec            = 'docs/queue-lanes.md'
        branch          = ('fix/tooling-{0}-{1}' -f $slug, $n)
        depends_on      = @()
        queue           = $Lane
        touches         = @('scripts/', 'docs/')
        status          = 'pending'
        stage           = 'new'
        pr              = $null
        attempts        = 0
        claimed_by_pid  = $null
        last_error      = $null
        progress        = @()
        notes           = ''
        claimed_at      = $null
        tooling_fix_for = [string]$BlockedTask.id
    }
}

# A tooling fix may change only scripts/ and docs/. An empty list is refused:
# a diff that cannot be read must not merge.
function Test-ToolingFixDiff([string[]]$Paths) {
    $items = @($Paths | Where-Object { $_ } | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' })
    if ($items.Count -eq 0) { return $false }
    foreach ($path in $items) {
        if ($path -notmatch '^(scripts|docs)/') { return $false }
    }
    $true
}

# A triage `repair` routes the task back through the normal claim and architect
# run: status pending, stage implemented, plus one trailing `architect-repair`
# event. Scan progress from the end; the first of the lifecycle events decides.
function Test-PendingArchitectRepair($Task) {
    if ([string]$Task.stage -ne 'implemented') { return $false }
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    $entries = @($Task.progress)
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        $event = [string]$entries[$i].event
        if ($event -in @('architect-repair', 'reviewed', 'implemented', 'merged', 'operator-fixed')) {
            return ($event -eq 'architect-repair')
        }
    }
    $false
}

function Get-ArchitectBriefKind($Task) {
    if (Test-PendingArchitectRepair $Task) { return 'repair' }
    'normal'
}

# Empty string means the architect repair is allowed; otherwise a one-line
# refusal reason. Only a delivery-stage block with budget left, no substantive
# spec/baseline/protocol evidence, and a recorded failure signal (a verified
# `pr-conflict` event or a delivery-failure fingerprint) qualifies.
function Get-ArchitectRepairRefusal($Task, $Verdict) {
    if ([string]$Task.stage -notin @('reviewed', 'pr_open')) {
        return ('not a delivery-stage block (stage {0})' -f $Task.stage)
    }
    $prior = Get-ArchitectRepairCount $Task
    if ($prior -ge $script:ArchitectRepairLimit) {
        return ('architect repair budget spent ({0}/{1})' -f $prior, $script:ArchitectRepairLimit)
    }
    # A triage verdict may carry a structured substantive flag. It is
    # authoritative when present; legacy verdicts fall back to marker
    # matching, which ignores a marker inside a negated clause.
    $substantive = $null
    if ($Verdict -and $Verdict.PSObject.Properties['Substantive'] -and $null -ne $Verdict.Substantive) {
        $substantive = [bool]$Verdict.Substantive
    }
    $texts = @()
    if ($Verdict) {
        if ($Verdict.PSObject.Properties['Reason'] -and $Verdict.Reason) { $texts += [string]$Verdict.Reason }
        if ($Verdict.PSObject.Properties['Evidence'] -and $Verdict.Evidence) { $texts += [string]$Verdict.Evidence }
    }
    if ($Task.PSObject.Properties['last_error'] -and $Task.last_error) { $texts += [string]$Task.last_error }
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        foreach ($entry in @($Task.progress)) {
            if ([string]$entry.event -eq 'pr-conflict' -and $entry.detail) {
                $texts += [string]$entry.detail
            }
        }
    }
    $haystack = $texts -join "`n"
    $markers = @(
        'test-data/expected/', 'function-baselines.json', 'query-baselines.json',
        'docs/test-specs/', 'proto/', 'wire protocol', 'protocol conflict',
        'spec conflict', 'baseline conflict'
    )
    if ($substantive -eq $true) {
        foreach ($marker in $markers) {
            if ($haystack.IndexOf($marker, [System.StringComparison]::OrdinalIgnoreCase) -ge 0) {
                return ('substantive spec/baseline/protocol item: {0}' -f $marker)
            }
        }
        return 'triage marked the repair as substantive'
    }
    if ($substantive -ne $false) {
        foreach ($marker in $markers) {
            if (Test-SubstantiveMarker $haystack $marker) {
                return ('substantive spec/baseline/protocol item: {0}' -f $marker)
            }
        }
    }
    # A repair needs a machine-checkable failure signal on the task record: a
    # verified `pr-conflict` event or a delivery-failure fingerprint. A clean,
    # healthily merging tree has nothing to repair. A fingerprint carried only
    # by the triage verdict does not count; only the task record does.
    $current = Get-DeliveryFailureInfo $Task
    $hasConflict = $false
    if ($Task.PSObject.Properties['progress'] -and $Task.progress) {
        foreach ($entry in @($Task.progress)) {
            if ([string]$entry.event -eq 'pr-conflict') { $hasConflict = $true; break }
        }
    }
    if (-not $hasConflict -and -not $current.Fingerprint) {
        return 'no machine-checkable failure signal (no pr-conflict event or delivery failure fingerprint)'
    }
    # A failure with the same fingerprint as an earlier repair is not a new
    # defect: refuse so the same failure cannot loop. A newly revealed,
    # distinct failure is allowed within the hard cap.
    $fingerprint = if ($current.Fingerprint) { $current.Fingerprint }
        elseif ($Verdict -and $Verdict.PSObject.Properties['Fingerprint'] -and $Verdict.Fingerprint) { [string]$Verdict.Fingerprint }
        else { '' }
    if ($fingerprint -and ((Get-ArchitectRepairFingerprints $Task) -contains $fingerprint)) {
        return ('this failure signature was already repaired: {0}' -f $fingerprint)
    }
    ''
}

# The one transition shared by the triage `repair` verdict and the PR follow-up
# repair route, so the budget and the identical-failure guard cannot diverge.
# Get-ArchitectRepairRefusal stays the authority: a refusal returns without
# mutating the task. On success the task restarts at `implemented` and one
# trailing `architect-repair` event carries the failure identity.
function Invoke-ArchitectRepairRoute($Task, $Verdict) {
    $refusal = Get-ArchitectRepairRefusal $Task $Verdict
    if ($refusal) {
        return [pscustomobject]@{ Routed = $false; Refusal = $refusal; Detail = ''; Fingerprint = '' }
    }
    $reason = if ($Verdict -and $Verdict.PSObject.Properties['Reason'] -and $Verdict.Reason) { [string]$Verdict.Reason } else { '(no reason)' }
    $evidence = if ($Verdict -and $Verdict.PSObject.Properties['Evidence'] -and $Verdict.Evidence) { [string]$Verdict.Evidence } else { '' }
    $prior = Get-ArchitectRepairCount $Task
    $Task.status = 'pending'
    $Task.stage = 'implemented'
    $Task.attempts = 0
    $Task.claimed_at = $null
    $Task.claimed_by_pid = $null
    $Task.last_error = $null
    $detail = 'architect repair {0}/{1}: {2}' -f ($prior + 1), $script:ArchitectRepairLimit, $reason
    $failureInfo = Get-DeliveryFailureInfo $Task
    $fingerprint = if ($failureInfo.Fingerprint) { $failureInfo.Fingerprint }
        elseif ($Verdict -and $Verdict.PSObject.Properties['Fingerprint'] -and $Verdict.Fingerprint) { [string]$Verdict.Fingerprint }
        else { '' }
    $substantive = if ($Verdict -and $Verdict.PSObject.Properties['Substantive']) { $Verdict.Substantive } else { $null }
    Add-TaskProgressEvent $Task 'architect-repair' $detail @{
        fingerprint = $fingerprint
        tip         = $failureInfo.Tip
        kind        = $failureInfo.Kind
        diagnosis   = ('{0} | {1}' -f $reason, $evidence)
        substantive = $substantive
    }
    if ($fingerprint) {
        $Task | Add-Member -NotePropertyName failure_signature -NotePropertyValue $fingerprint -Force
    }
    [pscustomobject]@{ Routed = $true; Refusal = ''; Detail = $detail; Fingerprint = $fingerprint }
}

# The triage fix gate is path-scoped: a docs change and a Java sample change
# run a narrower command with a shorter cap than the full D3 gate. Command is
# the argv array the gate child runs; the executable stays the current host.
function Get-TriageGatePlan([string[]]$Paths) {
    $gatePath = Join-Path $script:RepoRoot 'scripts\gate.ps1'
    $gateCommand = @('-NoProfile', '-File', $gatePath, '-Base', 'origin/main')
    $paths = @($Paths | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' } | Where-Object { $_ })
    if ($paths.Count -eq 0) {
        return [pscustomobject]@{ Kind = 'full'; TimeoutMinutes = 20; Command = $gateCommand }
    }
    # Mirror scripts/gate.ps1 Test-DocsOnly: docs/ and *.md outside the tooling
    # and configuration directories (including CLAUDE.md), minus docs files that
    # Rust tests read and any path under a Rust-surface directory.
    $docsOnly = $true
    $rustSurfacePrefixes = @(
        'sdk/', 'crates/', 'proto/', 'test-harness/',
        'samples/rust-sample/', 'test-data/', 'config/'
    )
    $rustDocs = @(
        'docs/developer/sidecar-guide.md',
        'docs/developer/grpc-deployment.md',
        'docs/adr/0003-odbc-object-model.md',
        'docs/adr/0005-dsn-setup-dialog.md',
        'docs/adr/0007-grpc-transport.md',
        'docs/adr/0007-grpc-transport-grill-notes.md',
        'docs/adr/0023-server-sdk-router.md',
        'docs/agent-changes/gitattributes-agent-dir-normalize.md',
        'docs/deferred.md',
        'docs/deferred/open.md',
        'AGENTS.md',
        'CONTRIBUTING.md'
    )
    foreach ($path in $paths) {
        if ($rustDocs -contains $path -or $path -like 'docs/deferred/archive/*') {
            $docsOnly = $false
            break
        }
        if (@($rustSurfacePrefixes | Where-Object {
                    $path.StartsWith($_, [System.StringComparison]::Ordinal)
                }).Count -gt 0) {
            $docsOnly = $false
            break
        }
        if ($path -like 'docs/*') { continue }
        if ($path -like '.claude/*' -or $path -eq 'CLAUDE.md' -or
            $path -like 'config/*' -or $path -like 'scripts/*' -or
            $path -like '.github/*') {
            $docsOnly = $false
            break
        }
        if ($path -like '*.md') { continue }
        $docsOnly = $false
        break
    }
    if ($docsOnly) {
        return [pscustomobject]@{ Kind = 'docs'; TimeoutMinutes = 5; Command = $gateCommand }
    }
    # Mirror scripts/gate.ps1 Test-ScriptsOnly: only scripts/ and non-Rust-read
    # docs/, with at least one scripts/ path.
    $scriptsOnly = $true
    $hasScripts = $false
    foreach ($path in $paths) {
        if (@($rustSurfacePrefixes | Where-Object {
                    $path.StartsWith($_, [System.StringComparison]::Ordinal)
                }).Count -gt 0) {
            $scriptsOnly = $false
            break
        }
        if ($path -like 'scripts/*') {
            $hasScripts = $true
            continue
        }
        if ($path -like 'docs/*') {
            if ($rustDocs -contains $path -or $path -like 'docs/deferred/archive/*') {
                $scriptsOnly = $false
                break
            }
            continue
        }
        $scriptsOnly = $false
        break
    }
    if ($scriptsOnly -and $hasScripts) {
        return [pscustomobject]@{ Kind = 'scripts'; TimeoutMinutes = 10; Command = $gateCommand }
    }
    $javaOnly = $true
    foreach ($path in $paths) {
        if ($path -notlike 'samples/java-sample/*') { $javaOnly = $false; break }
    }
    if ($javaOnly) {
        return [pscustomobject]@{
            Kind           = 'java'
            TimeoutMinutes = 12
            Command        = @('-NoProfile', '-Command', 'mvn -B -f samples/java-sample/pom.xml verify')
        }
    }
    [pscustomobject]@{ Kind = 'full'; TimeoutMinutes = 20; Command = $gateCommand }
}

# The refusal detail names the full fix commit and branch so the queue never
# leaves a gated-but-refused fix unnamed.
function Format-TriageFixRefusalDetail([string]$Reason, [string]$Commit, [string]$Branch) {
    if ($Commit) {
        return ('triage escalate: fix refused: {0}; fix commit {1} remains on {2}' -f $Reason, $Commit, $Branch)
    }
    'triage escalate: fix refused: {0}' -f $Reason
}

# Run the path-scoped gate on the fix commit in a child process. The runner is
# the verification authority: a triage child cannot be trusted to report a gate
# it did not run, and the lane's headless allowlist may not include gate.ps1.
function Invoke-TriageFixGate([string]$Commit, [string[]]$Paths = @()) {
    $plan = Get-TriageGatePlan $Paths
    $command = @($plan.Command)
    if ($plan.Kind -ne 'java' -and $script:TriageFixGatePath) {
        # Test override: run the caller's gate script in place of scripts/gate.ps1.
        $command[2] = [string]$script:TriageFixGatePath
    }
    if ($plan.Kind -ne 'java') {
        $gatePath = [string]$command[2]
        if (-not (Test-Path -LiteralPath $gatePath)) {
            return [pscustomobject]@{ Ok = $false; Message = ("gate script not found: {0}" -f $gatePath) }
        }
    }
    # The gate compares against origin/main; refresh it before the run. A
    # fetch failure is not fatal (offline), but the gate then uses the local
    # origin/main ref.
    try { [void](& git -C $script:RepoRoot fetch origin 2>$null) } catch { }
    $head = [string](& git -C $script:RepoRoot rev-parse HEAD 2>$null)
    if ($head.Trim() -ne $Commit) {
        return [pscustomobject]@{ Ok = $false; Message = ("the worktree HEAD {0} is not the fix commit {1}" -f $head.Trim(), $Commit) }
    }
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = (Get-Process -Id $PID).Path
    foreach ($arg in @($command)) {
        $psi.ArgumentList.Add([string]$arg)
    }
    $psi.WorkingDirectory = $script:RepoRoot
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    $proc = [System.Diagnostics.Process]::Start($psi)
    $stdout = $proc.StandardOutput.ReadToEndAsync()
    $stderr = $proc.StandardError.ReadToEndAsync()
    $timeoutMinutes = [int]$plan.TimeoutMinutes
    $exited = $proc.WaitForExit([int]([Math]::Max(1, $timeoutMinutes) * 60 * 1000))
    if (-not $exited) {
        try { $proc.Kill($true) } catch { }
        return [pscustomobject]@{ Ok = $false; Message = ("gate timed out after {0} minute(s)" -f $timeoutMinutes) }
    }
    $proc.WaitForExit()
    $text = $stdout.GetAwaiter().GetResult() + "`n" + $stderr.GetAwaiter().GetResult()
    $tail = (@($text -split "`r?`n" | Where-Object { $_ } | Select-Object -Last 12) -join ' | ')
    if ($proc.ExitCode -ne 0) {
        return [pscustomobject]@{ Ok = $false; Message = (Remove-CredentialText ("gate exit {0}: {1}" -f $proc.ExitCode, $tail)) }
    }
    [pscustomobject]@{ Ok = $true; Message = 'gate pass' }
}

# The first complete top-level JSON object in $Text, or $null. String-aware so
# a brace inside a quoted message does not end the object early.
function Get-JsonObjectFromText([string]$Text) {
    if (-not $Text) { return $null }
    $start = $Text.IndexOf('{')
    if ($start -lt 0) { return $null }
    $depth = 0
    $end = -1
    $inString = $false
    $escaped = $false
    for ($i = $start; $i -lt $Text.Length; $i++) {
        $ch = $Text[$i]
        if ($inString) {
            if ($escaped) {
                $escaped = $false
            } elseif ($ch -eq [char]'\') {
                $escaped = $true
            } elseif ($ch -eq [char]'"') {
                $inString = $false
            }
            continue
        }
        if ($ch -eq [char]'"') {
            $inString = $true
        } elseif ($ch -eq [char]'{') {
            $depth++
        } elseif ($ch -eq [char]'}') {
            $depth--
            if ($depth -eq 0) { $end = $i; break }
        }
    }
    if ($end -lt 0) { return $null }
    $Text.Substring($start, $end - $start + 1)
}

# Every top-level JSON object in the text, in order. The follow-up architect's
# stdout can carry more than one object (for example a relayed watcher report
# before its own verdict), so the caller decides which one is authoritative.
function Get-JsonObjectsFromText([string]$Text) {
    $objects = [System.Collections.Generic.List[string]]::new()
    if (-not $Text) { return @() }
    $index = 0
    while ($index -lt $Text.Length) {
        $start = $Text.IndexOf('{', $index)
        if ($start -lt 0) { break }
        $depth = 0
        $end = -1
        $inString = $false
        $escaped = $false
        for ($i = $start; $i -lt $Text.Length; $i++) {
            $ch = $Text[$i]
            if ($inString) {
                if ($escaped) {
                    $escaped = $false
                } elseif ($ch -eq [char]'\') {
                    $escaped = $true
                } elseif ($ch -eq [char]'"') {
                    $inString = $false
                }
                continue
            }
            if ($ch -eq [char]'"') {
                $inString = $true
            } elseif ($ch -eq [char]'{') {
                $depth++
            } elseif ($ch -eq [char]'}') {
                $depth--
                if ($depth -eq 0) { $end = $i; break }
            }
        }
        if ($end -lt 0) { break }
        $objects.Add($Text.Substring($start, $end - $start + 1))
        $index = $end + 1
    }
    return $objects.ToArray()
}

function ConvertFrom-TriageVerdict([string]$Text) {
    $json = Get-JsonObjectFromText $Text
    if (-not $json) { return $null }
    try { $obj = $json | ConvertFrom-Json } catch { return $null }
    if ($null -eq $obj -or -not $obj.PSObject.Properties['action']) { return $null }
    $action = ([string]$obj.action).Trim().ToLowerInvariant()
    if ($action -notin @('fix', 'retry', 'skip', 'defer', 'escalate', 'repair', 'tooling')) { return $null }
    $reason = if ($obj.PSObject.Properties['reason']) { Remove-CredentialText ([string]$obj.reason) } else { '' }
    $evidence = if ($obj.PSObject.Properties['evidence']) { Remove-CredentialText ([string]$obj.evidence) } else { '' }
    $commit = if ($obj.PSObject.Properties['commit']) { ([string]$obj.commit).Trim() } else { '' }
    $gate = if ($obj.PSObject.Properties['gate']) { Remove-CredentialText ([string]$obj.gate) } else { '' }
    $substantive = $null
    if ($obj.PSObject.Properties['substantive']) {
        $raw = $obj.substantive
        if ($raw -is [bool]) { $substantive = $raw }
        elseif ([string]$raw -match '^(?i:true|yes|1)$') { $substantive = $true }
        elseif ([string]$raw -match '^(?i:false|no|0)$') { $substantive = $false }
    }
    [pscustomobject]@{
        Action      = $action
        Reason      = $reason
        Evidence    = $evidence
        Commit      = $commit
        Gate        = $gate
        Substantive = $substantive
    }
}

# The architect's delivery-follow-up decision after it watches the PR. The
# architect's final answer is the last JSON object in stdout; an earlier object
# may be a relayed watcher report, so take the last object that parses as a
# valid verdict rather than the first.
function ConvertFrom-PrFollowUpVerdict([string]$Text) {
    $objects = @(Get-JsonObjectsFromText $Text)
    for ($i = $objects.Count - 1; $i -ge 0; $i--) {
        try { $obj = $objects[$i] | ConvertFrom-Json } catch { continue }
        if ($null -eq $obj -or -not $obj.PSObject.Properties['action']) { continue }
        $action = ([string]$obj.action).Trim().ToLowerInvariant()
        if ($action -notin @('merge', 'pending', 'repair', 'blocked', 'escalate')) { continue }
        $reason = if ($obj.PSObject.Properties['reason']) { Remove-CredentialText ([string]$obj.reason) } else { '' }
        $evidence = if ($obj.PSObject.Properties['evidence']) { Remove-CredentialText ([string]$obj.evidence) } else { '' }
        $substantive = $null
        if ($obj.PSObject.Properties['substantive']) {
            $raw = $obj.substantive
            if ($raw -is [bool]) { $substantive = $raw }
            elseif ([string]$raw -match '^(?i:true|yes|1)$') { $substantive = $true }
            elseif ([string]$raw -match '^(?i:false|no|0)$') { $substantive = $false }
        }
        return [pscustomobject]@{
            Action      = $action
            Reason      = $reason
            Evidence    = $evidence
            Substantive = $substantive
        }
    }
    return $null
}

# A follow-up repair runs the mechanical check wait first: the wait owns
# CodeQL-only dismissal and the stale-base refresh, then routes the task to the
# architect repair brief when the failure survives. Only blocked and escalate
# stop delivery before that wait.
function Get-PrFollowUpDeliveryStop([string]$Action) {
    if ($Action -in @('blocked', 'escalate')) { return $Action }
    return ''
}

function Add-AttemptLogLine([string]$Path, [string]$Text) {
    if (-not $Path) { return }
    try { Add-Content -LiteralPath $Path -Value (Format-LogLine 'triage' 'verdict' $Text) -Encoding utf8 } catch { }
}

function Add-TriageOutputToLog([string]$Path, $Result) {
    if (-not $Path -or -not $Result) { return }
    try {
        Add-Content -LiteralPath $Path -Value '--- triage stdout ---' -Encoding utf8
        if ($Result.Stdout) { Add-Content -LiteralPath $Path -Value $Result.Stdout -Encoding utf8 }
        Add-Content -LiteralPath $Path -Value '--- triage stderr ---' -Encoding utf8
        if ($Result.Stderr) { Add-Content -LiteralPath $Path -Value $Result.Stderr -Encoding utf8 }
    } catch { }
}

# A `fix` verdict is validated and gated before the shared queue lock is
# taken: the gate can take minutes, and the other lane must not wait on it.
function Invoke-TriageFixVerdict([string]$TaskId, $Verdict, [string]$LogPath, [string]$TipBefore) {
    $reason = if ($Verdict.Reason) { [string]$Verdict.Reason } else { '(no reason)' }
    $task = Find-Task (Read-Queue) $TaskId
    if (-not $task -or -not (Test-TaskNeedsTriage $task)) {
        # The child finished after the task stopped needing triage (operator
        # mark-ready, another verdict, or removal). Record the dropped fix when
        # the task is no longer blocked so the commit is not delivered
        # unreported; a blocked-but-settled task is logged only, because a new
        # event after its settling triage event would make it eligible again.
        $rawCommit = if ($Verdict.PSObject.Properties['Commit']) { ([string]$Verdict.Commit).Trim() } else { '' }
        if ($task -and [string]$task.status -ne 'blocked') {
            $detail = if ($rawCommit) { 'task is {0}; fix dropped (commit {1})' -f $task.status, $rawCommit }
                else { 'task is {0}; fix dropped' -f $task.status }
            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $TaskId
                if ($current -and [string]$current.status -ne 'blocked') {
                    Add-TaskProgressEvent $current 'triage-fix-abandoned' $detail
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            Write-Stamped ('triage {0}: {1}' -f $TaskId, $detail)
            Add-AttemptLogLine $LogPath $detail
        } elseif ($task) {
            Write-Stamped ('triage {0}: fix dropped; task is blocked and already settled' -f $TaskId)
        } else {
            Write-Stamped ('triage {0}: fix dropped; task not found' -f $TaskId)
        }
        return
    }

    $commit = if ($Verdict.PSObject.Properties['Commit']) { ([string]$Verdict.Commit).Trim() } else { '' }
    $commitExists = $false
    if ($commit -match '^[0-9a-fA-F]{7,40}$') {
        $resolved = [string](& git -C $script:RepoRoot rev-parse --verify --quiet ($commit + '^{commit}') 2>$null)
        if ($LASTEXITCODE -eq 0 -and $resolved) {
            $commit = $resolved.Trim()
            $commitExists = $true
            # Compare the branch tip against the resolved full SHA, not the
            # short form the child reported.
            $Verdict.Commit = $commit
        }
    }
    $newTip = Get-TaskBranchTip ([string]$task.branch)
    $treeClean = ((@(& git -C $script:RepoRoot status --porcelain --untracked-files=no 2>$null) | Where-Object { $_ }).Count -eq 0)
    $changedPaths = @()
    if ($commitExists -and $TipBefore) {
        $rawChanged = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $TipBefore, $commit))
        $changedPaths = @(([string]$rawChanged) -split "`0" |
            ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
    }
    $oldTipIsAncestor = $false
    if ($commitExists -and $TipBefore) {
        & git -C $script:RepoRoot merge-base --is-ancestor $TipBefore $commit 2>$null
        $oldTipIsAncestor = ($LASTEXITCODE -eq 0)
    }
    $isTipAmend = $false
    if ($commitExists -and $TipBefore) {
        $isTipAmend = Test-TipCommitAmend $TipBefore $commit
    }
    # A pure message amend changes no files relative to the pre-triage tip, so
    # the gate plan is scoped to the amended commit's own paths (its diff
    # against its parent) instead of the empty net diff.
    $amendPaths = @()
    if ($isTipAmend) {
        $amendParent = [string](& git -C $script:RepoRoot rev-parse --verify --quiet "$commit^" 2>$null)
        if ($amendParent) {
            $rawAmend = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $amendParent.Trim(), $commit))
            if ($null -ne $rawAmend) {
                $amendPaths = @(([string]$rawAmend) -split "`0" |
                    ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
            }
        }
    }
    $headBranch = [string](& git -C $script:RepoRoot symbolic-ref --short -q HEAD 2>$null)
    $headOnTaskBranch = ($headBranch.Trim() -eq [string]$task.branch)
    # Refresh origin/main before deciding which merged paths are upstream; a
    # fetch failure is not fatal (offline), and the local ref is used.
    try { [void](& git -C $script:RepoRoot fetch origin 2>$null) } catch { }
    $fixPaths = @(Get-TriageFixOwnPaths $TipBefore $commit $changedPaths)
    $refusal = Get-TriageFixRefusal $task $Verdict $TipBefore $newTip $changedPaths $treeClean $commitExists $oldTipIsAncestor $headOnTaskBranch $fixPaths $isTipAmend
    $gateResult = $null
    $gateRefusal = $false
    if (-not $refusal) {
        # The runner, not the child, is the gate authority. The gate is scoped
        # to the paths the fix changed, including merge-resolution changes to
        # upstream paths that diff OldTip..Commit does not show.
        $gatePaths = if ($isTipAmend) {
            @($amendPaths)
        } else {
            @(@($changedPaths) + @($fixPaths) | Where-Object { $_ } | Select-Object -Unique)
        }
        $gateResult = Invoke-TriageFixGate $commit -Paths $gatePaths
        if (-not $gateResult.Ok) {
            $refusal = 'runner gate failed: {0}' -f $gateResult.Message
            $gateRefusal = $true
        }
    }

    $detail = ''
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if (-not $task -or -not (Test-TaskNeedsTriage $task)) {
            # The state changed while the gate ran (operator unblock, another
            # triage, remove). Record the commit so it is not delivered
            # unreported.
            if ($task) {
                Add-TaskProgressEvent $task 'triage-fix-abandoned' ('state changed during the gate; commit {0} remains on {1}' -f $commit, $task.branch)
                Save-Queue $queue
            } else {
                Write-Stamped ('triage {0}: fix abandoned; task removed during the gate (commit {1})' -f $TaskId, $commit)
            }
            return
        }
        if (-not $refusal) {
            if ($isTipAmend) { [void](Update-TaskAmendRecords $task $TipBefore $commit) }
            $task.status = 'pending'
            $task.stage = 'reviewed'
            $task.attempts = 0
            $task.claimed_at = $null
            $task.claimed_by_pid = $null
            $task.last_error = $null
            Clear-FailureFields $task
            $short = $commit.Substring(0, [Math]::Min(12, $commit.Length))
            $gateText = if ($gateResult) { [string]$gateResult.Message } else { 'gate pass' }
            $detail = 'triage fix {0}: {1} (gate: {2})' -f $short, $reason, $gateText
            $fixExtra = @{
                commit    = $commit
                gate      = $gateText
                paths     = @($changedPaths)
                diagnosis = ('{0} | {1}' -f $reason, $(if ($Verdict.Evidence) { [string]$Verdict.Evidence } else { '' }))
            }
            if ($isTipAmend) { $fixExtra['amend'] = $true }
            Add-TaskProgressEvent $task 'triage-fix' $detail $fixExtra
        } else {
            $task.status = 'blocked'
            # A gate-timeout or gate-failure refusal names the full commit so
            # the queue never leaves a gated-but-refused fix unnamed.
            $detail = if ($gateRefusal) { Format-TriageFixRefusalDetail $refusal $commit ([string]$task.branch) }
                else { 'triage escalate: fix refused: {0}' -f $refusal }
            $task.last_error = $detail
            # Settle the refusal so the idle poll does not respawn triage and
            # re-run a multi-minute gate forever.
            Add-TaskProgressEvent $task 'triage' $detail
        }
        Save-Queue $queue
    } finally {
        $lock.Dispose()
    }
    if ($detail) {
        Write-Stamped ('triage {0}: {1}' -f $TaskId, $detail)
        Add-AttemptLogLine $LogPath $detail
    }
}

function Invoke-TriageVerdict([string]$TaskId, $Verdict, [string]$LogPath, [string]$TipBefore = '') {
    if ($Verdict.Action -eq 'fix') {
        Invoke-TriageFixVerdict $TaskId $Verdict $LogPath $TipBefore
        return
    }
    $reason = if ($Verdict.Reason) { [string]$Verdict.Reason } else { '(no reason)' }
    $detail = ''
    $deferred = $null
    $abandoned = $false
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if (-not $task -or -not (Test-TaskNeedsTriage $task)) {
            # The child finished after the task stopped needing triage. Record
            # the dropped verdict when the task is no longer blocked; a
            # blocked-but-settled task is logged only so its settling triage
            # event stays last.
            $abandoned = $true
            if ($task -and [string]$task.status -ne 'blocked') {
                $detail = 'task is {0}; {1} verdict dropped' -f $task.status, $Verdict.Action
                Add-TaskProgressEvent $task 'triage-abandoned' $detail
                Save-Queue $queue
            } elseif ($task) {
                $detail = 'task is blocked and already settled; {0} verdict dropped' -f $Verdict.Action
            } else {
                $detail = 'task not found; {0} verdict dropped' -f $Verdict.Action
            }
        } else {
            $settle = $true
            switch ($Verdict.Action) {
                'retry' {
                    $prior = Get-TriageRetryCount $task
                    $retryTip = Get-TaskBranchTip ([string]$task.branch)
                    if (Get-IdenticalDeliveryBlock $task $retryTip) {
                        $task.status = 'blocked'
                        $detail = 'triage retry refused: identical deterministic failure on unchanged tip {0}' -f $retryTip
                        $task.last_error = $detail
                    } elseif ($prior -lt 2) {
                        $task.status = 'pending'
                        $task.attempts = 0
                        $task.claimed_at = $null
                        $task.claimed_by_pid = $null
                        $detail = 'triage retry {0}/2: {1}' -f ($prior + 1), $reason
                    } else {
                        $detail = 'triage retry budget exhausted: {0}' -f $reason
                        $task.last_error = $detail
                    }
                }
                'skip' {
                    $task.status = 'blocked'
                    $task.last_error = 'triage skip: {0}' -f $reason
                    $detail = 'triage skip: {0}' -f $reason
                }
                'defer' {
                    $detail = 'triage defer: {0}' -f $reason
                    $deferred = [pscustomobject]@{
                        Title     = [string]$task.title
                        Body      = ('Task {0} is blocked at {1}/{2}: {3}' -f $task.id, $task.stage, $task.status, $task.last_error)
                        Rationale = ('Triage deferred with evidence: {0}' -f $(if ($Verdict.Evidence) { [string]$Verdict.Evidence } else { '(none)' }))
                    }
                }
                'escalate' {
                    $task.status = 'blocked'
                    $task.last_error = 'triage escalate: {0}' -f $reason
                    $detail = 'triage escalate: {0}' -f $reason
                }
                'repair' {
                    $route = Invoke-ArchitectRepairRoute $task $Verdict
                    if ($route.Routed) {
                        $detail = $route.Detail
                        $settle = $false
                    } else {
                        $task.status = 'blocked'
                        $task.last_error = 'triage escalate: architect repair refused: {0}' -f $route.Refusal
                        $detail = $task.last_error
                    }
                }
                'tooling' {
                    $refusal = Get-ToolingRepairRefusal $task $Verdict
                    if (-not $refusal) {
                        $fix = New-ToolingFixTask $task $Verdict (Get-TaskLane $task)
                        if (-not (Find-Task $queue $fix.id)) {
                            $queue.tasks = @($queue.tasks) + $fix
                        }
                        $task.status = 'blocked'
                        $detail = 'triage tooling: fix queued as {0}' -f $fix.id
                        $task.last_error = $detail
                        Add-TaskProgressEvent $task 'tooling-fix-queued' $detail
                    } else {
                        $task.status = 'blocked'
                        $task.last_error = 'triage escalate: tooling repair refused: {0}' -f $refusal
                        $detail = $task.last_error
                    }
                }
            }
            if ($settle) { Add-TaskProgressEvent $task 'triage' $detail }
            Save-Queue $queue
        }
    } finally {
        $lock.Dispose()
    }
    if (-not $detail) { return }

    Write-Stamped ('triage {0}: {1}' -f $TaskId, $detail)
    Add-AttemptLogLine $LogPath $detail
    if ($abandoned) { return }
    if ($deferred) {
        $block = @(
            ('--- docs/deferred/open.md entry for {0} ---' -f $TaskId),
            ('## {0}' -f $deferred.Title),
            '',
            $deferred.Body,
            '',
            ('Rationale: {0}' -f $deferred.Rationale),
            '--- end deferred entry ---'
        ) -join "`n"
        Write-Host $block
        Add-AttemptLogLine $LogPath $block
    }
    if ($Verdict.Action -eq 'escalate') {
        $note = ('operator note: triage escalated {0}; task stays blocked' -f $TaskId)
        Write-Host $note
        Add-AttemptLogLine $LogPath $note
    }
}

function Register-InvalidTriageVerdict([string]$TaskId, [string]$Detail, [string]$LogPath) {
    $Detail = Remove-CredentialText ([string]$Detail)
    if (-not $Detail) { $Detail = 'no verdict returned' }
    $line = 'triage invalid: {0}' -f $Detail
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if ($task -and (Test-TaskNeedsTriage $task)) {
            Add-TaskProgressEvent $task 'triage-invalid' $line
            if ((Get-ConsecutiveInvalidTriageCount $task) -ge 2) {
                Add-TaskProgressEvent $task 'triage' ('triage invalid budget exhausted: {0}' -f $Detail)
            }
            Save-Queue $queue
        }
    } finally {
        $lock.Dispose()
    }
    Write-Stamped ('triage {0}: {1}' -f $TaskId, $line)
    Add-AttemptLogLine $LogPath $line
}

# acceptEdits: the triage child may repair a mechanical failure directly.
# The disallow list enforces the brief: it cannot push, mutate a PR, rewrite a
# branch, or mutate the queue itself. Read-only gh pr view/list/checks/diff
# stays available for diagnosis. The runner owns delivery and remains the sole
# queue mutator.
function Get-TriageDeniedTools {
    @(
        'Bash(git push:*)', 'PowerShell(git push:*)',
        'Bash(gh pr create:*)', 'PowerShell(gh pr create:*)',
        'Bash(gh pr merge:*)', 'PowerShell(gh pr merge:*)',
        'Bash(gh pr comment:*)', 'PowerShell(gh pr comment:*)',
        'Bash(gh pr ready:*)', 'PowerShell(gh pr ready:*)',
        'Bash(git reset:*)', 'PowerShell(git reset:*)',
        'Bash(git rebase:*)', 'PowerShell(git rebase:*)',
        'Bash(git merge:*)', 'PowerShell(git merge:*)',
        'Bash(git cherry-pick:*)', 'PowerShell(git cherry-pick:*)',
        'Bash(git update-ref:*)', 'PowerShell(git update-ref:*)',
        'Bash(git switch -c:*)', 'PowerShell(git switch -c:*)',
        'Bash(git switch -C:*)', 'PowerShell(git switch -C:*)',
        'Bash(git checkout -B:*)', 'PowerShell(git checkout -B:*)',
        'Bash(git checkout -f:*)', 'PowerShell(git checkout -f:*)',
        'Bash(git checkout --force:*)', 'PowerShell(git checkout --force:*)',
        'Bash(git branch -f:*)', 'PowerShell(git branch -f:*)',
        'Bash(git branch -D:*)', 'PowerShell(git branch -D:*)',
        'Bash(git branch --delete:*)', 'PowerShell(git branch --delete:*)',
        'Bash(git branch --force:*)', 'PowerShell(git branch --force:*)',
        'Bash(git pull --rebase:*)', 'PowerShell(git pull --rebase:*)',
        'Bash(git pull -r:*)', 'PowerShell(git pull -r:*)',
        'Bash(git pull --no-rebase:*)', 'PowerShell(git pull --no-rebase:*)',
        'Bash(git pull origin main:*)', 'PowerShell(git pull origin main:*)',
        'Bash(git pull origin main)', 'PowerShell(git pull origin main)',
        'Bash(git -C:*)', 'PowerShell(git -C:*)',
        'Bash(git -c:*)', 'PowerShell(git -c:*)',
        'Bash(git worktree:*)', 'PowerShell(git worktree:*)',
        'Bash(*queue-control.ps1*)', 'PowerShell(*queue-control.ps1*)',
        'Bash(*queue-runner.ps1*)', 'PowerShell(*queue-runner.ps1*)'
    )
}

function Invoke-TriageTask([string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task -or -not (Test-TaskNeedsTriage $task)) { return }
    $logPath = Get-TriageLogPath $TaskId
    $timeout = Get-StageTimeout $queue
    # Capture the branch tip before the child runs so a `fix` verdict can be
    # verified as a new commit on the task branch.
    $tipBefore = Get-TaskBranchTip ([string]$task.branch)
    $brief = Build-TriageBrief $task $logPath
    $denied = @(Get-TriageDeniedTools)
    $result = Invoke-Claude $brief $timeout $TaskId 0 'acceptEdits' $denied 'task-triage' 'triage' -AbortWhenNotBlocked
    Add-TriageOutputToLog $logPath $result
    if ($result.Aborted) {
        $abortLine = 'triage aborted: {0}' -f $result.Reason
        Write-Stamped ('triage {0}: aborted ({1})' -f $TaskId, $result.Reason)
        Add-AttemptLogLine $logPath $abortLine
        return
    }
    if ($result.TimedOut) {
        Register-InvalidTriageVerdict $TaskId ('triage timed out after {0} minutes' -f $timeout) $logPath
        return
    }
    $verdict = ConvertFrom-TriageVerdict $result.Stdout
    if ($null -eq $verdict) {
        $first = ($result.Stdout -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
        if (-not $first) { $first = Get-MeaningfulError $result.Stderr }
        Register-InvalidTriageVerdict $TaskId $first $logPath
        return
    }
    Invoke-TriageVerdict $TaskId $verdict $logPath $tipBefore
}

function Get-TriageCandidates($queue) {
    @(Get-Tasks $queue | Where-Object { (Get-TaskLane $_) -eq $QueueNumber -and (Test-TaskNeedsTriage $_) })
}

function Invoke-TriageForTask([string]$TaskId) {
    if (-not $script:TriageEnabled) { return }
    # Honor an operator stop: do not start a triage child after a drain.
    if ($script:DrainRequested -or $script:InterruptCount -ge 1) { return }
    $fresh = Find-Task (Read-Queue) $TaskId
    if (-not $fresh -or -not (Test-TaskNeedsTriage $fresh)) { return }
    $settlement = Get-TriageOperatorSettlement $fresh
    if ($settlement) {
        $detail = 'triage escalate: {0}' -f $settlement
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current -and (Test-TaskNeedsTriage $current)) {
                Add-TaskProgressEvent $current 'triage' $detail
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        Write-Stamped ('triage {0}: {1}' -f $TaskId, $detail)
        return
    }
    Write-Stamped ('triage {0}: spawning triage (last error: {1})' -f $fresh.id, $fresh.last_error)
    Invoke-TriageTask $TaskId
}

function Invoke-TriageCycle {
    if (-not $script:TriageEnabled) { return }
    $queue = Read-Queue
    foreach ($candidate in (Get-TriageCandidates $queue)) {
        Invoke-TriageForTask $candidate.id
    }
}
