
function Get-CheckVerdict($Rollup) {
    if ($null -eq $Rollup) {
        return [pscustomobject]@{ Ok = $false; Pending = @('no checks in rollup'); Failures = @() }
    }
    $checks = @($Rollup)
    if ($checks.Count -eq 0) {
        return [pscustomobject]@{ Ok = $false; Pending = @('no checks in rollup'); Failures = @() }
    }
    $pending = @()
    $failures = @()
    foreach ($check in $checks) {
        if ($null -eq $check) {
            $failures += 'null check in rollup'
            continue
        }
        $name = if ($check.name) { [string]$check.name } else { [string]$check.context }
        if (-not $name) { $name = '(unnamed)' }
        switch ([string]$check.__typename) {
            'CheckRun' {
                $conclusion = [string]$check.conclusion
                if ([string]$check.status -ne 'COMPLETED') {
                    $status = if ($check.status) { $check.status } else { 'status missing' }
                    $pending += ('{0} {1}' -f $name, $status)
                } elseif ($conclusion -notin @('SUCCESS', 'SKIPPED', 'NEUTRAL')) {
                    $failures += ('{0} {1}' -f $name, $(if ($conclusion) { $conclusion } else { 'conclusion missing' }))
                }
            }
            'StatusContext' {
                $state = [string]$check.state
                if ($state -eq 'PENDING' -or $state -eq 'EXPECTED') {
                    $pending += ('{0} {1}' -f $name, $state)
                } elseif ($state -ne 'SUCCESS') {
                    if ($state -eq 'ERROR' -or $state -eq 'FAILURE') {
                        $failures += ('{0} {1}' -f $name, $state)
                    } else {
                        $pending += ('{0} {1}' -f $name, $(if ($state) { $state } else { 'state missing' }))
                    }
                }
            }
            default {
                $failures += ('{0} unknown check type {1}' -f $name, [string]$check.__typename)
            }
        }
    }
    return [pscustomobject]@{
        Ok       = ($failures.Count -eq 0 -and $pending.Count -eq 0)
        Pending  = @($pending)
        Failures = @($failures)
    }
}

# Conservative Rust brace tracking: $true when the given 1-based line sits
# inside a `#[cfg(test)] mod ... { ... }` block. $null means the file could not
# be tracked with confidence (an open string, comment, or unbalanced brace), so
# the caller refuses to dismiss.
function Test-RustLineInCfgTestModule {
    param([string[]]$Lines, [int]$Line)

    $stack = [System.Collections.Generic.List[bool]]::new()
    $pendingCfgTest = $false
    $pendingMod = $false
    $inString = $false
    $inRawString = $false
    $rawHashes = 0
    $blockComment = 0

    $target = $Line - 1
    for ($li = 0; $li -lt $target; $li++) {
        $text = [string]$Lines[$li]
        $len = $text.Length
        $i = 0
        while ($i -lt $len) {
            $ch = $text[$i]
            if ($blockComment -gt 0) {
                if ($ch -eq '/' -and ($i + 1) -lt $len -and $text[$i + 1] -eq '*') { $blockComment++; $i += 2; continue }
                if ($ch -eq '*' -and ($i + 1) -lt $len -and $text[$i + 1] -eq '/') { $blockComment--; $i += 2; continue }
                $i++
                continue
            }
            if ($inRawString) {
                if ($ch -eq '"') {
                    $hashes = 0
                    while (($i + 1 + $hashes) -lt $len -and $text[$i + 1 + $hashes] -eq '#') { $hashes++ }
                    if ($hashes -ge $rawHashes) { $inRawString = $false; $i += 1 + $rawHashes; continue }
                }
                $i++
                continue
            }
            if ($inString) {
                if ($ch -eq '\') { $i += 2; continue }
                if ($ch -eq '"') { $inString = $false }
                $i++
                continue
            }
            if ($ch -eq '/' -and ($i + 1) -lt $len -and $text[$i + 1] -eq '/') { break }
            if ($ch -eq '/' -and ($i + 1) -lt $len -and $text[$i + 1] -eq '*') { $blockComment = 1; $i += 2; continue }
            $rest = $text.Substring($i)
            if ($ch -eq '#') {
                $attr = [System.Text.RegularExpressions.Regex]::Match($rest, '^#\s*\[\s*cfg\s*\(\s*test\s*\)\s*\]')
                if ($attr.Success) { $pendingCfgTest = $true; $i += $attr.Length; continue }
            }
            $atWordStart = ($i -eq 0 -or ($text[$i - 1] -notmatch '[A-Za-z0-9_]'))
            $raw = [System.Text.RegularExpressions.Regex]::Match($rest, '^(?:br|rb|r)(?<h>#{0,255})"')
            if ($raw.Success -and $atWordStart) {
                $inRawString = $true
                $rawHashes = $raw.Groups['h'].Length
                $i += $raw.Length
                continue
            }
            if (($ch -eq 'b' -or $ch -eq 'c') -and ($i + 1) -lt $len -and $text[$i + 1] -eq '"' -and $atWordStart) {
                $inString = $true
                $i += 2
                continue
            }
            if ($ch -eq '"') { $inString = $true; $i++; continue }
            if ($ch -eq "'") {
                $char = [System.Text.RegularExpressions.Regex]::Match($rest, "^'(?:\\.|[^\\'])'")
                if ($char.Success) { $i += $char.Length; continue }
            }
            if ($atWordStart -and $rest.StartsWith('mod') -and (($i + 3) -ge $len -or ($text[$i + 3] -notmatch '[A-Za-z0-9_]'))) {
                $pendingMod = $true
                $i += 3
                continue
            }
            if ($ch -eq '{') {
                $stack.Add(($pendingCfgTest -and $pendingMod))
                $pendingCfgTest = $false
                $pendingMod = $false
                $i++
                continue
            }
            if ($ch -eq '}') {
                if ($stack.Count -eq 0) { return $null }
                $stack.RemoveAt($stack.Count - 1)
                $pendingCfgTest = $false
                $pendingMod = $false
                $i++
                continue
            }
            if ($ch -eq ';') {
                $pendingCfgTest = $false
                $pendingMod = $false
                $i++
                continue
            }
            $i++
        }
    }
    if ($inString -or $inRawString -or $blockComment -gt 0) { return $null }
    return [bool]($stack -contains $true)
}

# Classifies one code-scanning alert location as 'test', 'shipped', or
# 'ambiguous'. ReadFile takes a repo-relative path and returns its lines, or
# $null when the file cannot be read.
function Get-CodeQlAlertLocationClass {
    param([string]$Path, [int]$Line, [scriptblock]$ReadFile)

    if (-not $Path) { return 'ambiguous' }
    $path = $Path -replace '\\', '/'
    while ($path.StartsWith('./')) { $path = $path.Substring(2) }
    if ($Line -le 0) { return 'ambiguous' }
    if ($path -like 'test-harness/tests/*' -or $path -like 'sdk/abi-tests/tests/*') { return 'test' }
    # Standing 2026-12-13 approval: the perf tool's serve() error path logs an
    # internal error message, not a credential. Only this rule/location is
    # approved; any other rule in this file still needs human triage.
    if ($path -eq 'tools/perf/src/lib.rs') { return 'perf-tool' }
    if ($path -notlike 'sdk/*') { return 'ambiguous' }
    if ($path -notlike '*.rs') { return 'shipped' }
    if (-not $ReadFile) { return 'ambiguous' }
    $lines = $null
    try { $lines = & $ReadFile $path } catch { return 'ambiguous' }
    if ($null -eq $lines) { return 'ambiguous' }
    $lines = @($lines | ForEach-Object { [string]$_ })
    if ($Line -gt $lines.Count) { return 'ambiguous' }
    $inside = Test-RustLineInCfgTestModule -Lines $lines -Line $Line
    if ($null -eq $inside) { return 'ambiguous' }
    if ($inside) { return 'test' }
    return 'shipped'
}

# The code-scanning check run has the name CodeQL and no Actions workflow; the
# CodeQL workflow's own job is named Analyze Rust and is not this check.
function Find-CodeQlCheck($Rollup) {
    foreach ($check in @($Rollup)) {
        if ($null -eq $check) { continue }
        $name = if ($check.name) { [string]$check.name } else { [string]$check.context }
        $workflow = if ($check.PSObject.Properties['workflowName']) { [string]$check.workflowName } else { '' }
        if ($name -eq 'CodeQL' -and -not $workflow) { return $check }
    }
    return $null
}

# Returns the failing check when the rollup's only failure is the code-scanning
# CodeQL check; otherwise $null and the delivery keeps today's behavior.
function Get-CodeQlOnlyFailure($Rollup) {
    $verdict = Get-CheckVerdict $Rollup
    if (@($verdict.Failures).Count -ne 1) { return $null }
    $check = Find-CodeQlCheck $Rollup
    if ($null -eq $check) { return $null }
    $single = Get-CheckVerdict @($check)
    if (@($single.Failures).Count -ne 1) { return $null }
    if ([string]$single.Failures[0] -ne [string]$verdict.Failures[0]) { return $null }
    $name = if ($check.name) { [string]$check.name } else { [string]$check.context }
    [pscustomobject]@{ Name = $name; Check = $check }
}

# Pure decision for the standing approvals: dismiss every open alert only when
# every one is a dismissible rule, attributable to this PR, and either provably
# test-only (2026-12-12) or the approved perf-tool false positive (2026-12-13).
# Any refusal leaves Dismiss empty.
function Get-CodeQlDismissalDecision {
    param(
        [object[]]$Alerts,
        [int]$PrNumber,
        [scriptblock]$ReadFile
    )

    $dismissibleRules = @('rust/cleartext-logging', 'rust/hard-coded-cryptographic-value')
    $refs = @("refs/pull/$PrNumber/merge", "refs/pull/$PrNumber/head")
    $dismiss = [System.Collections.Generic.List[object]]::new()
    $refusals = [System.Collections.Generic.List[string]]::new()
    $items = @($Alerts)
    if ($items.Count -eq 0) {
        $refusals.Add('no open code-scanning alerts were listed for this PR')
    }
    foreach ($alert in $items) {
        if ($null -eq $alert) {
            $refusals.Add('a listed alert was empty')
            continue
        }
        $number = if ($alert.number) { [int]$alert.number } else { 0 }
        $rule = if ($alert.rule) { [string]$alert.rule.id } else { '' }
        $instance = $alert.most_recent_instance
        $ref = if ($instance) { [string]$instance.ref } else { '' }
        $path = if ($instance -and $instance.location) { [string]$instance.location.path } else { '' }
        $line = if ($instance -and $instance.location) { [int]$instance.location.start_line } else { 0 }
        $where = if ($path) { '{0}:{1}' -f $path, $line } else { '(no location)' }
        if ($refs -notcontains $ref) {
            $refusals.Add(("alert #{0} is on '{1}', not this PR ({2})" -f $number, $ref, ($refs -join ' or ')))
            continue
        }
        if ($dismissibleRules -notcontains $rule) {
            $refusals.Add(("alert #{0} rule '{1}' is not a dismissible test-only rule" -f $number, $rule))
            continue
        }
        $class = Get-CodeQlAlertLocationClass -Path $path -Line $line -ReadFile $ReadFile
        switch ($class) {
            'test' {
                $dismiss.Add([pscustomobject]@{ Number = $number; Rule = $rule; Path = $path; Line = $line })
            }
            'perf-tool' {
                if ($rule -eq 'rust/cleartext-logging') {
                    $dismiss.Add([pscustomobject]@{ Number = $number; Rule = $rule; Path = $path; Line = $line })
                } else {
                    $refusals.Add(("alert #{0} ({1}) is not the approved perf-tool false positive at {2}" -f $number, $rule, $where))
                }
            }
            'shipped' {
                $refusals.Add(("alert #{0} ({1}) is in shipped code at {2}" -f $number, $rule, $where))
            }
            default {
                $refusals.Add(("alert #{0} ({1}) location {2} is ambiguous" -f $number, $rule, $where))
            }
        }
    }
    [pscustomobject]@{
        Dismiss  = if ($refusals.Count -eq 0) { @($dismiss) } else { @() }
        Refusals = @($refusals)
    }
}

function Get-CodeQlAlertDismissUrl([int]$Number) {
    # gh expands {owner}/{repo}; a -f format string would parse them as format
    # items and throw.
    "repos/{owner}/{repo}/code-scanning/alerts/$Number"
}

# Lists this PR's open alerts, dismisses the ones the decision proves test-only,
# and restarts the analysis. Returns $true when delivery should resume the
# check wait; on any refusal it records a triage event and returns $false, which
# keeps today's checks-failed behavior.
function Invoke-CodeQlAlertDismissal {
    param(
        [string]$PrNumber,
        [string]$TaskId,
        [scriptblock]$ListAlerts,
        [scriptblock]$ReadFile,
        [scriptblock]$DismissAlert,
        [scriptblock]$RestartAnalysis
    )

    if (-not $ListAlerts) {
        $ListAlerts = {
            param([string]$Pr)
            $raw = @(gh api --paginate --slurp "repos/{owner}/{repo}/code-scanning/alerts?state=open&pr=$Pr" 2>&1)
            if ($LASTEXITCODE -ne 0) {
                return [pscustomobject]@{ Ok = $false; Alerts = @(); Message = ((@($raw) -join ' ').Trim()) }
            }
            try { $pages = (@($raw) -join "`n") | ConvertFrom-Json } catch {
                return [pscustomobject]@{ Ok = $false; Alerts = @(); Message = 'the alert listing was not JSON' }
            }
            $listed = @(foreach ($page in @($pages)) { foreach ($a in @($page)) { $a } })
            [pscustomobject]@{ Ok = $true; Alerts = $listed; Message = '' }
        }
    }
    if (-not $ReadFile) {
        $ReadFile = {
            param([string]$Path)
            $full = Join-Path $script:RepoRoot $Path
            if (-not (Test-Path -LiteralPath $full -PathType Leaf)) { return $null }
            try { Get-Content -LiteralPath $full -ErrorAction Stop } catch { return $null }
        }
    }
    if (-not $DismissAlert) {
        $DismissAlert = {
            param($Alert)
            $perfTool = ([string]$Alert.Path -eq 'tools/perf/src/lib.rs')
            $reason = if ($perfTool) { 'dismissed_reason=false positive' } else { 'dismissed_reason=used in tests' }
            $comment = if ($perfTool) {
                'dismissed_comment=Perf-tool CodeQL cleartext-logging false positive dismissed by PR delivery under the standing operator approval of 2026-12-13.'
            } else {
                'dismissed_comment=Test-only CodeQL alert dismissed by PR delivery under the standing operator approval of 2026-12-12.'
            }
            $raw = @(gh api -X PATCH (Get-CodeQlAlertDismissUrl $Alert.Number) `
                    -f state=dismissed -f $reason -f $comment 2>&1)
            [pscustomobject]@{ Ok = ($LASTEXITCODE -eq 0); Message = ((@($raw) -join ' ').Trim()) }
        }
    }
    if (-not $RestartAnalysis) {
        $RestartAnalysis = {
            param([string]$Pr)
            $sha = ([string](@(gh pr view $Pr --json headRefOid --jq '.headRefOid' 2>$null) | Select-Object -First 1)).Trim()
            if (-not $sha) {
                return [pscustomobject]@{ Ok = $false; Message = 'could not resolve the PR head SHA' }
            }
            $runId = ([string](@(gh run list --workflow CodeQL --commit $sha --limit 1 --json databaseId --jq '.[0].databaseId' 2>$null) | Select-Object -First 1)).Trim()
            if (-not $runId) {
                return [pscustomobject]@{ Ok = $false; Message = ("no CodeQL run was found for {0}" -f $sha) }
            }
            $failed = @(gh run rerun $runId --failed 2>&1)
            if ($LASTEXITCODE -eq 0) {
                return [pscustomobject]@{ Ok = $true; Message = '' }
            }
            $whole = @(gh run rerun $runId 2>&1)
            if ($LASTEXITCODE -eq 0) {
                return [pscustomobject]@{ Ok = $true; Message = '' }
            }
            $status = ([string](@(gh run view $runId --json status --jq '.status' 2>$null) | Select-Object -First 1)).Trim()
            if ($status -in @('queued', 'in_progress', 'waiting', 'pending')) {
                return [pscustomobject]@{ Ok = $true; Message = '' }
            }
            $message = (@($failed) + @($whole) | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) -join ' '
            [pscustomobject]@{ Ok = $false; Message = ("gh run rerun {0} failed: {1}" -f $runId, $message) }
        }
    }

    $listed = & $ListAlerts $PrNumber
    if ($null -eq $listed -or -not $listed.Ok) {
        $message = if ($listed) { $listed.Message } else { 'no result' }
        Add-DeliveryProgress $TaskId 'triage' ('PR #{0} CodeQL alert listing failed: {1}' -f $PrNumber, $message)
        return $false
    }
    $decision = Get-CodeQlDismissalDecision -Alerts @($listed.Alerts) -PrNumber ([int]$PrNumber) -ReadFile $ReadFile
    if (@($decision.Refusals).Count -gt 0) {
        $reason = (@($decision.Refusals) -join '; ')
        Add-DeliveryProgress $TaskId 'triage' ('PR #{0} CodeQL failure not auto-dismissed: {1}' -f $PrNumber, $reason)
        return $false
    }
    foreach ($alert in @($decision.Dismiss)) {
        $result = & $DismissAlert $alert
        if ($null -eq $result -or -not $result.Ok) {
            $message = if ($result) { $result.Message } else { 'no result' }
            Add-DeliveryProgress $TaskId 'triage' ('PR #{0} CodeQL alert #{1} dismissal failed: {2}' -f $PrNumber, $alert.Number, $message)
            return $false
        }
        Add-DeliveryProgress $TaskId 'codeql-dismissed' ('alert #{0} {1} {2}:{3}' -f $alert.Number, $alert.Rule, $alert.Path, $alert.Line)
    }
    $restarted = & $RestartAnalysis $PrNumber
    if ($null -eq $restarted -or -not $restarted.Ok) {
        $message = if ($restarted) { $restarted.Message } else { 'no result' }
        Add-DeliveryProgress $TaskId 'triage' ('PR #{0} CodeQL analysis restart failed: {1}' -f $PrNumber, $message)
        return $false
    }
    return $true
}

# After a restart, the rollup can still report the previous completed failure
# for a few seconds. Wait until the CodeQL check leaves that state so the next
# rollup read does not mistake the stale result for a fresh failure.
function Wait-ForCodeQlCheckRestart {
    param([string]$PrNumber, [int]$WaitMinutes)

    $deadline = [DateTime]::UtcNow.AddMinutes([Math]::Max(1, $WaitMinutes))
    while ([DateTime]::UtcNow -lt $deadline) {
        $json = gh pr view $PrNumber --json statusCheckRollup 2>$null
        if ($LASTEXITCODE -eq 0 -and $json) {
            $check = Find-CodeQlCheck (($json | ConvertFrom-Json).statusCheckRollup)
            if ($null -eq $check) { return $true }
            $status = [string]$check.status
            $conclusion = [string]$check.conclusion
            if ($status -ne 'COMPLETED' -or $conclusion -in @('SUCCESS', 'SKIPPED', 'NEUTRAL')) { return $true }
        }
        Start-Sleep -Seconds 10
    }
    return $false
}

# A required context that never reports is not pending: GitHub treats it as
# expected forever, so the PR stays BLOCKED while every reported check passes.
# A pull-request run uses the workflow file from the PR's own head, so a branch
# cut before a ci.yml job rename reports the old names and never satisfies the
# new required ones.
function Get-MissingCheckContexts {
    param([string[]]$Required, [string[]]$Reported)
    $seen = @{}
    foreach ($name in @($Reported)) {
        if ($name) { $seen[[string]$name] = $true }
    }
    @(@($Required) | Where-Object { $_ -and -not $seen.ContainsKey([string]$_) })
}

function Get-RequiredCheckContexts([string]$PrNumber) {
    $base = ([string](gh pr view $PrNumber --json baseRefName --jq '.baseRefName' 2>$null)).Trim()
    if (-not $base) { return @() }
    $lines = @(gh api "repos/{owner}/{repo}/branches/$base/protection/required_status_checks" 2>$null)
    if ($LASTEXITCODE -ne 0 -or $lines.Count -eq 0) { return @() }
    try { $view = ($lines -join "`n") | ConvertFrom-Json } catch { return @() }
    # `contexts` is the legacy list; `checks` is the app-scoped form. Take both.
    @(@($view.contexts) + @($view.checks | ForEach-Object { $_.context }) |
        Where-Object { $_ } | ForEach-Object { [string]$_ } | Select-Object -Unique)
}

function Get-ReportedCheckNames([string]$PrNumber) {
    $lines = @(gh pr checks $PrNumber --json name 2>$null)
    if ($lines.Count -eq 0) { return @() }
    try { $view = ($lines -join "`n") | ConvertFrom-Json } catch { return @() }
    @(@($view) | ForEach-Object { [string]$_.name } | Where-Object { $_ })
}

function Get-MissingRequiredChecks([string]$PrNumber) {
    $required = @(Get-RequiredCheckContexts $PrNumber)
    if ($required.Count -eq 0) { return @() }
    @(Get-MissingCheckContexts -Required $required -Reported @(Get-ReportedCheckNames $PrNumber))
}

function Wait-ForCheckRegistration {
    param(
        [string]$PrNumber,
        [int]$WaitMinutes,
        [scriptblock]$Probe,
        [scriptblock]$Sleep,
        [scriptblock]$UtcNow,
        [scriptblock]$MergeableProbe = $null
    )
    $deadline = (& $UtcNow).AddMinutes($WaitMinutes)
    while ((& $UtcNow) -lt $deadline) {
        if ($MergeableProbe -and (& $MergeableProbe)) {
            return [pscustomobject]@{ Conflict = $true; Output = @(); Code = 0 }
        }
        $result = & $Probe
        if ($null -eq $result -or -not (@($result.Output) -match 'no checks reported')) {
            return $result
        }
        $remaining = ($deadline - (& $UtcNow)).TotalSeconds
        if ($remaining -le 0) { break }
        & $Sleep ([Math]::Min(10, $remaining))
    }
    return $null
}

function Get-MergeConflictState($Json) {
    if (-not $Json) { return 'UNKNOWN' }
    try { $view = $Json | ConvertFrom-Json } catch { return 'UNKNOWN' }
    $mergeable = [string]$view.mergeable
    if ($mergeable -eq 'CONFLICTING') { return 'CONFLICTING' }
    if ([string]$view.mergeStateStatus -eq 'DIRTY' -and $mergeable -and $mergeable -ne 'UNKNOWN') { return 'CONFLICTING' }
    if ($mergeable -eq 'MERGEABLE') { return 'MERGEABLE' }
    'UNKNOWN'
}

# Poll a mergeability probe while GitHub reports UNKNOWN and return the first
# CONFLICTING or MERGEABLE state, or UNKNOWN once the bounded window expires.
function Resolve-MergeConflictState {
    param(
        [scriptblock]$Probe,
        [int]$WaitSeconds,
        [int]$IntervalSeconds,
        [scriptblock]$Sleep,
        [scriptblock]$UtcNow
    )
    $deadline = (& $UtcNow).AddSeconds($WaitSeconds)
    while ((& $UtcNow) -lt $deadline) {
        $json = & $Probe
        # A failed probe (gh error, no output) is not a reported state: stop
        # instead of spending the poll window on it.
        if (-not $json) { return 'UNKNOWN' }
        $state = Get-MergeConflictState $json
        if ($state -ne 'UNKNOWN') { return $state }
        $remaining = ($deadline - (& $UtcNow)).TotalSeconds
        if ($remaining -le 0) { break }
        & $Sleep ([Math]::Min($IntervalSeconds, $remaining))
    }
    'UNKNOWN'
}

function Get-PrConflictPaths {
    param(
        [string]$PrNumber,
        [string]$Branch,
        [scriptblock]$StateProbe = $null,
        [scriptblock]$PathProbe = $null
    )
    if (-not $StateProbe) {
        $StateProbe = { gh pr view $PrNumber --json mergeable,mergeStateStatus 2>$null }.GetNewClosure()
    }
    if (-not $PathProbe) {
        # No GetNewClosure() here: it would bind the probe to a new module
        # where this script's functions are not visible when the runner is
        # invoked with & (the documented launch form), and the probe would
        # fail to resolve Get-ConflictingPaths. The probe runs in this
        # function's scope, so it sees $Branch without a closure.
        $PathProbe = { Get-ConflictingPaths $Branch }
    }
    $sleep = { param($Seconds) Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * [double]$Seconds)) }
    $utcNow = { [DateTime]::UtcNow }
    $state = Resolve-MergeConflictState -Probe $StateProbe -WaitSeconds $script:MergeConflictWaitSeconds `
        -IntervalSeconds $script:MergeConflictPollSeconds -Sleep $sleep -UtcNow $utcNow
    if ($state -ne 'CONFLICTING') { return @() }
    @(& $PathProbe | Where-Object { $_ })
}

function Test-PrConflicting {
    param(
        [string]$PrNumber,
        [string]$Branch,
        [scriptblock]$StateProbe = $null,
        [scriptblock]$PathProbe = $null
    )
    @(Get-PrConflictPaths -PrNumber $PrNumber -Branch $Branch -StateProbe $StateProbe -PathProbe $PathProbe).Count -gt 0
}

# Prefer the pushed tip; the local branch can be stale.
function Get-ConflictMergeRef([string]$Branch, [bool]$RemoteExists) {
    if (-not $Branch) { return '' }
    if ($RemoteExists) { return "origin/$Branch" }
    $Branch
}

function Get-ConflictPathsFromMergeTree($Output, [int]$ExitCode) {
    if ($ExitCode -eq 0) { return @() }
    if ($ExitCode -gt 1) { return @() }   # git error, not a conflict
    $lines = @($Output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($lines.Count -le 1) { return @() }
    # The first line is the written tree OID; with --name-only the rest are
    # paths. Drop informational/conflict messages in case the caller did not
    # pass --no-messages.
    $diagnostic = '^(Auto-merging\s|CONFLICT\s*\(|CONFLICT:\s|Merge conflict in\s|warning:\s|fatal:\s|error:\s|hint:\s)'
    @($lines | Select-Object -Skip 1 | Where-Object { $_ -notmatch $diagnostic })
}

function Get-ConflictingPaths([string]$Branch) {
    if (-not $Branch) { return @() }
    try {
        # A stale origin/main would hide a conflict; refresh it, but fall back
        # to the local refs when the fetch fails.
        & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null

        # The remote tip is authoritative. The local branch can be stale, for
        # example after a delivery resumed at stage pr_open from another
        # worktree; merging it can miss the real conflict.
        $remoteRef = "origin/$Branch"
        $remoteTip = @(& git -C $script:RepoRoot rev-parse --verify --quiet $remoteRef 2>$null)
        $remoteExists = ($LASTEXITCODE -eq 0 -and $remoteTip.Count -gt 0)
        $mergeRef = Get-ConflictMergeRef $Branch $remoteExists

        # Read merge-tree output as UTF-8 with core.quotepath=false so a
        # non-ASCII conflicting path is not quoted. merge-tree exits 1 when
        # there are conflicts, so keep stdout on a non-zero exit and pass the
        # exit code through.
        $exitCode = 0
        $output = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'merge-tree', '--write-tree', '--name-only', '--no-messages', 'origin/main', $mergeRef) -AllowNonZero -ExitCode ([ref]$exitCode)
        if ($exitCode -eq 0) { return @() }
        $lines = @(([string]$output) -split "`r?`n")
        Get-ConflictPathsFromMergeTree $lines $exitCode
    } catch { @() }
}

# Verify a local branch still merges cleanly with the refreshed origin/main
# after a conflict-repair replay. Fetches origin first. A merge-tree failure
# (exit > 1) or an unresolvable origin/main leaves Ok false and Conflict false
# so the caller fails closed; exit 1 sets Conflict with the conflicting paths;
# exit 0 sets Ok with the origin/main tip the branch was verified against.
function Get-ReplayMergeCheck([string]$Branch) {
    $result = [pscustomobject]@{ Ok = $false; Conflict = $false; Paths = @(); MainTip = ''; Message = '' }
    if (-not $Branch) { $result.Message = 'task branch missing'; return $result }
    try {
        & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            $result.Message = 'could not refresh origin/main (git fetch failed)'
            return $result
        }
        $mainTip = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet origin/main 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $mainTip) { $result.Message = 'could not resolve origin/main'; return $result }
        $result.MainTip = $mainTip
        $exitCode = 0
        $output = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'merge-tree', '--write-tree', '--name-only', '--no-messages', 'origin/main', $Branch) -AllowNonZero -ExitCode ([ref]$exitCode)
        if ($exitCode -eq 0) { $result.Ok = $true; return $result }
        if ($exitCode -gt 1) {
            $firstLine = @(([string]$output) -split "`r?`n" | Where-Object { $_.Trim() } | Select-Object -First 1)
            $result.Message = if ($firstLine.Count -gt 0) { ([string]$firstLine[0]).Trim() } else { ('git merge-tree exited {0}' -f $exitCode) }
            return $result
        }
        $lines = @(([string]$output) -split "`r?`n")
        $paths = @(Get-ConflictPathsFromMergeTree $lines $exitCode)
        if ($paths.Count -eq 0) {
            $result.Message = 'git merge-tree reported a conflict with no paths'
            return $result
        }
        $result.Conflict = $true
        $result.Paths = $paths
        return $result
    } catch {
        $result.Message = $_.Exception.Message
        return $result
    }
}

# Commits on the branch that origin/main does not already carry, by patch, as
# SHA + subject records. A repair replay preserves subjects (cherry-pick keeps
# the message), so these identify the reviewed commits before and after a
# force-push. A commit whose patch already landed upstream is excluded: its
# replay is an empty pick that drops it, so it is not a reviewed subject to
# preserve.
function Get-BranchCommitRecords([string]$Branch) {
    if (-not $Branch) { return @() }
    try {
        $output = @(& git -C $script:RepoRoot rev-list --cherry-pick --right-only --no-merges --format='%H%x09%s' "origin/main...$Branch" 2>$null)
        if ($LASTEXITCODE -ne 0) { return @() }
        $records = @()
        foreach ($line in $output) {
            $text = ([string]$line).TrimEnd("`r")
            if ($text -match '^commit [0-9a-f]{7,64}$') { continue }
            $parts = $text -split "`t", 2
            if ($parts.Count -lt 2) { continue }
            $sha = ([string]$parts[0]).Trim()
            $subject = ([string]$parts[1]).Trim()
            if (-not $sha -or -not $subject) { continue }
            $records += [pscustomobject]@{ Sha = $sha; Subject = $subject }
        }
        return @($records)
    } catch { @() }
}

function Get-BranchCommitSubjects([string]$Branch) {
    @(Get-BranchCommitRecords $Branch | ForEach-Object { $_.Subject })
}

# True when the commit has more than one parent (a merge commit). A merge commit
# is not a reviewed commit: a triage conflict-resolution merge is never
# cherry-picked, and its subject is not a reviewed subject to preserve.
function Test-CommitIsMerge([string]$Commit) {
    if (-not $Commit) { return $false }
    try {
        $resolved = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet ("{0}^{{commit}}" -f $Commit) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $resolved) { return $false }
        $parentsRaw = ([string](@(& git -C $script:RepoRoot rev-list --parents -n 1 $resolved 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $parentsRaw) { return $false }
        $parentFields = @($parentsRaw -split '\s+' | Where-Object { $_ })
        return ($parentFields.Count -gt 2)
    } catch { return $false }
}

# True when the commit is a two-parent merge whose second parent is origin/main
# or an ancestor of it. Fetches origin/main first so the ancestry check is not
# stale. Fails closed on a missing object, a non-merge, or an unresolvable
# origin/main.
function Test-MergeSecondParentIsOriginMain([string]$Commit, [string]$RepoRoot = $script:RepoRoot, [switch]$NoFetch) {
    if (-not $Commit) { return $false }
    try {
        $resolved = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{commit}}" -f $Commit) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $resolved) { return $false }
        $parentsRaw = ([string](@(& git -C $RepoRoot rev-list --parents -n 1 $resolved 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $parentsRaw) { return $false }
        $parentFields = @($parentsRaw -split '\s+' | Where-Object { $_ })
        if ($parentFields.Count -ne 3) { return $false }
        $secondParent = $parentFields[2]
        if (-not $NoFetch) {
            & git -C $RepoRoot fetch --quiet origin 2>$null | Out-Null
            if ($LASTEXITCODE -ne 0) { return $false }
        }
        $mainTip = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet 'origin/main^{commit}' 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $mainTip) { return $false }
        & git -C $RepoRoot merge-base --is-ancestor $secondParent $mainTip 2>$null
        return ($LASTEXITCODE -eq 0)
    } catch { return $false }
}

# True when the candidate is an accepted base for a runner catch-up merge:
# the reviewed tip, an amend of it with the same tree, the latest recorded
# review/triage-fix commit (with every recorded fix commit still an ancestor),
# or the fast-forwarded origin/<branch> tip.
function Test-CatchUpBase([string]$Candidate, [string]$RecordedTip, [string]$RemoteTip, [string[]]$FixCommits, [string]$RecordedTree, [string]$RepoRoot) {
    if (-not $Candidate) { return $false }
    $fixes = @($FixCommits | Where-Object { $_ })
    if ($fixes.Count -gt 0) {
        foreach ($fixCommit in $fixes) {
            & git -C $RepoRoot merge-base --is-ancestor $fixCommit $Candidate 2>$null
            if ($LASTEXITCODE -ne 0) { return $false }
        }
        $latestFix = $fixes[$fixes.Count - 1]
        if ($Candidate -eq $latestFix) { return $true }
        if ($RemoteTip -and $RemoteTip -eq $Candidate) { return $true }
        return $false
    }
    if ($Candidate -eq $RecordedTip) { return $true }
    $candidateTree = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{tree}}" -f $Candidate) 2>$null) | Select-Object -First 1) ?? '').Trim()
    if ($RecordedTree -and $candidateTree -and $RecordedTree -eq $candidateTree) { return $true }
    if ($RemoteTip -and $RemoteTip -eq $Candidate) {
        & git -C $RepoRoot merge-base --is-ancestor $RecordedTip $Candidate 2>$null
        if ($LASTEXITCODE -eq 0) { return $true }
    }
    return $false
}

# True when the branch tip is the runner's catch-up merge of origin/main on top
# of the reviewed snapshot, or a chain of such merges (for example a second
# delivery after main moved again). Each merge must have origin/main (or an
# ancestor) as its second parent; walking back over the first-parent chain must
# reach an accepted base.
function Test-IsRunnerMainCatchUpMerge($Task, [string]$RecordedTip, [string]$BranchTip, [string]$RepoRoot = $script:RepoRoot) {
    if (-not $RecordedTip -or -not $BranchTip) { return $false }
    try {
        $resolved = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{commit}}" -f $BranchTip) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $resolved) { return $false }
        # Fetch once for the whole chain walk; each merge check reuses origin/main.
        & git -C $RepoRoot fetch --quiet origin 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { return $false }
        $branch = ''
        if ($Task -and $Task.PSObject.Properties['branch']) { $branch = ([string]$Task.branch).Trim() }
        $remoteTip = ''
        if ($branch) {
            $remoteTip = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("refs/remotes/origin/{0}" -f $branch) 2>$null) | Select-Object -First 1) ?? '').Trim()
        }
        $fixCommits = @()
        if ($Task -and $Task.PSObject.Properties['progress'] -and $Task.progress) {
            $entries = @($Task.progress)
            $lastReviewerIndex = -1
            for ($i = $entries.Count - 1; $i -ge 0; $i--) {
                $candidate = $entries[$i]
                if ($null -eq $candidate) { continue }
                if ([string]$candidate.event -eq 'reviewer-start') { $lastReviewerIndex = $i; break }
            }
            for ($i = $lastReviewerIndex + 1; $i -lt $entries.Count; $i++) {
                $candidate = $entries[$i]
                if ($null -eq $candidate) { continue }
                $eventName = [string]$candidate.event
                if ($eventName -in @('triage-fix', 'review-fix-done', 'operator-fixed', 'pr-link')) {
                    $fixCommit = ''
                    if ($candidate.PSObject.Properties['commit']) { $fixCommit = ([string]$candidate.commit).Trim() }
                    if ($fixCommit) { $fixCommits += $fixCommit }
                }
            }
        }
        $recordedTree = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^{{tree}}" -f $RecordedTip) 2>$null) | Select-Object -First 1) ?? '').Trim()
        $current = $resolved
        $seen = @{}
        $depth = 0
        while ($true) {
            $depth++
            if ($depth -gt 50) { return $false }
            if ($seen.ContainsKey($current)) { return $false }
            $seen[$current] = $true
            $parentsRaw = ([string](@(& git -C $RepoRoot rev-list --parents -n 1 $current 2>$null) | Select-Object -First 1) ?? '').Trim()
            if (-not $parentsRaw) { return $false }
            $parentFields = @($parentsRaw -split '\s+' | Where-Object { $_ })
            if ($parentFields.Count -ne 3) { return $false }
            if (-not (Test-MergeSecondParentIsOriginMain $current $RepoRoot -NoFetch)) { return $false }
            $firstParent = $parentFields[1]
            if (Test-CatchUpBase $firstParent $RecordedTip $remoteTip $fixCommits $recordedTree $RepoRoot) { return $true }
            $firstParentsRaw = ([string](@(& git -C $RepoRoot rev-list --parents -n 1 $firstParent 2>$null) | Select-Object -First 1) ?? '').Trim()
            $firstFields = @($firstParentsRaw -split '\s+' | Where-Object { $_ })
            if ($firstFields.Count -eq 3 -and (Test-MergeSecondParentIsOriginMain $firstParent $RepoRoot -NoFetch)) {
                $current = $firstParent
                continue
            }
            return $false
        }
    } catch { return $false }
}

# True when the branch tip is the fast-forwarded origin/<branch> tip and the
# reviewed snapshot is still an ancestor. The runner fast-forwards the local
# branch before the delivery guard; main may not have moved since the review.
function Test-IsRunnerRemoteTipFastForward($Task, [string]$RecordedTip, [string]$BranchTip, [string]$RepoRoot = $script:RepoRoot) {
    if (-not $RecordedTip -or -not $BranchTip) { return $false }
    try {
        $branch = ''
        if ($Task -and $Task.PSObject.Properties['branch']) { $branch = ([string]$Task.branch).Trim() }
        if (-not $branch) { return $false }
        $remotes = @(& git -C $RepoRoot remote 2>$null | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
        if ($remotes -notcontains 'origin') { return $false }
        & git -C $RepoRoot fetch --quiet origin 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { return $false }
        $remoteTip = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("refs/remotes/origin/{0}" -f $branch) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $remoteTip -or $remoteTip -ne $BranchTip) { return $false }
        & git -C $RepoRoot merge-base --is-ancestor $RecordedTip $BranchTip 2>$null
        return ($LASTEXITCODE -eq 0)
    } catch { return $false }
}

# True when origin/main already carries every line the commit removed and
# every line it added. Such a commit's cherry-pick onto origin/main is empty
# (or only an upstream extension of the same added line remains), so the replay
# being verified does not need it. Fails closed on any missing object, path,
# or hunk content.
function Test-CommitUpstreamSubsumed([string]$Commit) {
    if (-not $Commit) { return $false }
    try {
        $resolved = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet ("{0}^{{commit}}" -f $Commit) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $resolved) { return $false }
        # A merge commit's first-parent diff can look subsumed by main and would
        # flip a diverged push state to replayed. Only single-parent commits
        # are considered; a root commit has no parent and is never subsumed.
        $parentsRaw = ([string](@(& git -C $script:RepoRoot rev-list --parents -n 1 $resolved 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $parentsRaw) { return $false }
        $parentFields = @($parentsRaw -split '\s+' | Where-Object { $_ })
        if ($parentFields.Count -gt 2) { return $false }
        $parent = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet ("{0}^" -f $resolved) 2>$null) | Select-Object -First 1) ?? '').Trim()
        if (-not $parent) { return $false }
        $pathsRaw = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', $parent, $resolved)
        if ($null -eq $pathsRaw) { return $false }
        $paths = @(([string]$pathsRaw) -split "`0" |
            ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
        if ($paths.Count -eq 0) { return $false }
        foreach ($path in $paths) {
            $diff = Get-GitUtf8Text $script:RepoRoot @('diff', '--no-color', '-U0', $parent, $resolved, '--', $path)
            if ($null -eq $diff) { return $false }
            $removed = @()
            $added = @()
            $inHunk = $false
            foreach ($line in @(([string]$diff) -split "`n")) {
                $text = ([string]$line).TrimEnd("`r")
                if ($text.StartsWith('@@')) { $inHunk = $true; continue }
                if (-not $inHunk) { continue }
                if ($text.StartsWith('\')) { continue }
                if ($text.StartsWith('-')) { $removed += $text.Substring(1); continue }
                if ($text.StartsWith('+')) { $added += $text.Substring(1); continue }
            }
            if ($removed.Count -eq 0 -and $added.Count -eq 0) { return $false }
            $mainRaw = Get-GitUtf8Text $script:RepoRoot @('cat-file', '-p', ("origin/main:{0}" -f $path))
            if ($null -eq $mainRaw) { return $false }
            $mainLines = @(([string]$mainRaw) -split "`n" | ForEach-Object { ([string]$_).TrimEnd("`r") })
            # Drop the single trailing empty element a final newline produces so
            # an added blank line requires a real blank line in main and an
            # empty file yields an empty array.
            if ($mainLines.Count -gt 0 -and $mainLines[-1] -eq '') {
                if ($mainLines.Count -eq 1) {
                    $mainLines = @()
                } else {
                    $mainLines = @($mainLines[0..($mainLines.Count - 2)])
                }
            }
            foreach ($line in $removed) {
                if ($mainLines -ccontains $line) { return $false }
            }
            foreach ($line in $added) {
                if ($line -eq '') {
                    if ($mainLines -cnotcontains '') { return $false }
                    continue
                }
                if ($mainLines -ccontains $line) { continue }
                # Allow an upstream extension of the same added line only for a
                # substantial line; a short prefix like '}' or '- Needed: new'
                # is not evidence the change landed upstream.
                if ($line.Length -lt 24) { return $false }
                $found = $false
                foreach ($mainLine in $mainLines) {
                    if ($mainLine.StartsWith($line, [System.StringComparison]::Ordinal)) { $found = $true; break }
                    # An upstream rewrite of the same row can shorten the line
                    # the commit edited (for example, main removed a trailing
                    # column). Accept a substantial main line that is a prefix
                    # of both the removed and the added line; requiring the
                    # removed-line prefix ties it to the row this commit edits
                    # instead of any unrelated main line that merely prefixes
                    # an added line.
                    if ($mainLine.Length -ge 24 -and
                        $line.StartsWith($mainLine, [System.StringComparison]::Ordinal) -and
                        @($removed | Where-Object { $_.StartsWith($mainLine, [System.StringComparison]::Ordinal) }).Count -gt 0) {
                        $found = $true; break
                    }
                }
                if (-not $found) { return $false }
            }
        }
        return $true
    } catch { return $false }
}

# Reviewed subjects the replay no longer carries. An empty replayed range has
# lost every reviewed subject. Pure; the runner uses it before it pushes.
function Get-MissingReplaySubjects {
    param([string[]]$Reviewed = @(), [string[]]$Replayed = @())
    $reviewedSet = @($Reviewed | Where-Object { $_ } | Select-Object -Unique)
    $replayedSet = @($Replayed | Where-Object { $_ })
    if ($replayedSet.Count -eq 0) { return $reviewedSet }
    @($reviewedSet | Where-Object { $replayedSet -notcontains $_ })
}

# Reviewed commits whose subject the replay no longer carries and whose changes
# origin/main does not already carry. A commit that origin/main already
# subsumes is upstream work dropped by an empty pick, not a lost reviewed
# commit.
function Get-MissingReplayCommits($ReviewedCommits = @(), [string[]]$Replayed = @()) {
    $replayedSet = @($Replayed | Where-Object { $_ })
    $missing = @()
    foreach ($record in @($ReviewedCommits)) {
        if ($null -eq $record) { continue }
        $subject = if ($record.PSObject.Properties['Subject']) { ([string]$record.Subject).Trim() } else { '' }
        if (-not $subject) { continue }
        if ($replayedSet -contains $subject) { continue }
        $sha = if ($record.PSObject.Properties['Sha']) { ([string]$record.Sha).Trim() } else { '' }
        if ($sha -and (Test-CommitIsMerge $sha)) { continue }
        if ($sha -and (Test-CommitUpstreamSubsumed $sha)) { continue }
        $missing += $subject
    }
    @($missing | Select-Object -Unique)
}

# Resolve the replay source and the reviewed subjects before the repair agent
# runs. The replay starts from the remote tip, never the local branch tip: the
# local branch can lag origin/<branch> (for example when a replay was pushed
# from another session), and replaying from it would omit that remote-only
# commit, so the leased force-push would drop it.
function Get-RepairReplayPlan([string]$Branch) {
    if (-not $Branch) {
        return [pscustomobject]@{ Ok = $false; Reason = 'task branch missing'; SourceTip = ''; Subjects = @(); Commits = @() }
    }
    $remoteTipOutput = @(& git -C $script:RepoRoot rev-parse --verify "origin/$Branch" 2>$null | Where-Object { $_ })
    $remoteTip = if ($remoteTipOutput.Count -gt 0) { ([string]$remoteTipOutput[0]).Trim() } else { '' }
    if (-not $remoteTip) {
        return [pscustomobject]@{ Ok = $false; Reason = ("could not resolve origin/{0} before repair; refusing to push without a lease" -f $Branch); SourceTip = ''; Subjects = @(); Commits = @() }
    }
    $commits = @(Get-BranchCommitRecords $remoteTip | Where-Object { -not (Test-CommitIsMerge $_.Sha) })
    [pscustomobject]@{
        Ok = $true
        Reason = ''
        SourceTip = $remoteTip
        Subjects = @($commits | ForEach-Object { $_.Subject })
        Commits = $commits
    }
}

# The task's last deterministic failure, when a bounded CI excerpt is available
# and the evidence is not substantive. The task-coder delivery repair may fix
# it in the same replay. Pure: the caller fetches the excerpt.
function Get-KnownReplayFailure($Task, [string]$Excerpt) {
    $info = Get-DeliveryFailureInfo $Task
    if (-not $info.Fingerprint) {
        return [pscustomobject]@{ Available = $false; Reason = 'no failure fingerprint'; Fingerprint = ''; Excerpt = '' }
    }
    if ($info.Kind -ne 'deterministic') {
        return [pscustomobject]@{ Available = $false; Reason = ('failure kind is {0}' -f $info.Kind); Fingerprint = $info.Fingerprint; Excerpt = '' }
    }
    if (-not $Excerpt) {
        return [pscustomobject]@{ Available = $false; Reason = 'no failed CI log excerpt'; Fingerprint = $info.Fingerprint; Excerpt = '' }
    }
    $markers = @(
        'test-data/expected/', 'function-baselines.json', 'query-baselines.json',
        'docs/test-specs/', 'proto/', 'wire protocol', 'protocol conflict',
        'spec conflict', 'baseline conflict'
    )
    foreach ($marker in $markers) {
        if (Test-SubstantiveMarker $Excerpt $marker) {
            return [pscustomobject]@{ Available = $false; Reason = ('substantive failure evidence: {0}' -f $marker); Fingerprint = $info.Fingerprint; Excerpt = $Excerpt }
        }
    }
    [pscustomobject]@{ Available = $true; Reason = ''; Fingerprint = $info.Fingerprint; Excerpt = $Excerpt }
}

# Paths changed by the combined replay fix commit, read raw (UTF-8, NUL
# delimited, no rename detection) so a non-ASCII or renamed forbidden path
# reaches the refusal check unquoted and with both sides of a rename.
function Get-CombinedReplayFixPaths([string]$ReplayedTip, [string]$Tip) {
    $raw = Get-GitUtf8Text $script:RepoRoot @('-c', 'core.quotepath=false', 'diff', '--name-only', '-z', '--no-renames', ("{0}..{1}" -f $ReplayedTip, $Tip))
    return @(([string]$raw) -split "`0" |
        ForEach-Object { ([string]$_) -replace '\\', '/' } | Where-Object { $_ })
}

# Empty string means the combined replay+fix is acceptable; otherwise a
# one-line refusal. The replay parent must carry every reviewed subject and the
# fix must be one allowed commit on top of it.
function Get-CombinedReplayFixRefusal($Task, [string]$Tip, [string]$ReplayedTip, [string]$TipSubject, [string]$ReplayTipSubject, [string[]]$ReviewedSubjects, [string[]]$ReplayedSubjects, [string[]]$FixPaths, [bool]$TreeClean, [bool]$CommitExists, [bool]$OldTipIsAncestor, [bool]$HeadOnTaskBranch, [string]$PreMergeTip = '') {
    if (-not $Tip) { return 'combined repair has no branch tip' }
    if (-not $ReplayedTip) { return 'combined repair has no replay parent' }
    if ($Tip -eq $ReplayedTip) { return 'combined repair has no fix commit on top of the replay' }
    if (Test-CommitIsMerge $Tip) {
        return 'combined repair fix must be a single commit on top of the replay, not a merge commit'
    }
    if ($PreMergeTip) {
        $tipParentsRaw = ([string](@(& git -C $script:RepoRoot rev-list --parents -n 1 $Tip 2>$null) | Select-Object -First 1) ?? '').Trim()
        $tipParentFields = @($tipParentsRaw -split '\s+' | Where-Object { $_ })
        if ($tipParentFields.Count -ne 2 -or $tipParentFields[1] -ne $ReplayedTip) {
            return 'combined repair fix must be a single commit on top of the replay'
        }
    }
    if ($TipSubject -and (@($ReviewedSubjects) -contains $TipSubject)) {
        return ('the tip is a reviewed commit, not a new fix commit: {0}' -f $TipSubject)
    }
    if (-not $ReplayTipSubject) {
        return 'combined repair replay parent has no subject'
    }
    if (Test-CommitIsMerge $ReplayedTip) {
        if (-not (Test-MergeSecondParentIsOriginMain $ReplayedTip)) {
            return 'combined repair replay parent must be a merge of origin/main'
        }
        if ($PreMergeTip) {
            $replayParentsRaw = ([string](@(& git -C $script:RepoRoot rev-list --parents -n 1 $ReplayedTip 2>$null) | Select-Object -First 1) ?? '').Trim()
            $replayParentFields = @($replayParentsRaw -split '\s+' | Where-Object { $_ })
            if ($replayParentFields.Count -ne 3 -or $replayParentFields[1] -ne $PreMergeTip) {
                return 'combined repair replay parent must be the merge of origin/main on top of the pre-merge tip'
            }
        }
    } elseif (@($ReviewedSubjects) -notcontains $ReplayTipSubject) {
        return 'combined repair must add exactly one fix commit on top of the replayed commits'
    }
    $missing = @(Get-MissingReplaySubjects -Reviewed $ReviewedSubjects -Replayed $ReplayedSubjects)
    if ($missing.Count -gt 0) {
        return ('reviewed commits missing after replay: {0}' -f ($missing -join '; '))
    }
    $verdict = [pscustomobject]@{ Action = 'fix'; Commit = $Tip }
    $refusal = Get-TriageFixRefusal $Task $verdict $ReplayedTip $Tip $FixPaths $TreeClean $CommitExists $OldTipIsAncestor $HeadOnTaskBranch
    if ($refusal) { return $refusal }
    ''
}

function Invoke-ArchitectConflictRepair([string]$TaskId, [string]$PrNumber, [string[]]$Paths) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return [pscustomobject]@{ Ok = $false; Reason = 'task missing' } }
    $timeout = Get-StageTimeout $queue
    $branch = [string]$task.branch
    $raceBound = [int]$script:ConflictRepairRaceRetries
    $maxAttempts = 1 + $raceBound
    $attempt = 0
    $briefPaths = @($Paths)
    while ($true) {
        $attempt++
        # Fetch first, then resolve the replay plan. The runner pushes without
        # force, so a branch that moved meanwhile fails the push instead of
        # being overwritten.
        & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
        $plan = Get-RepairReplayPlan $branch
        if (-not $plan.Ok) {
            return [pscustomobject]@{ Ok = $false; Reason = $plan.Reason }
        }
        $replaySource = [string]$plan.SourceTip
        $reviewedCommits = @($plan.Commits)
        $excerpt = if ($PrNumber) { Get-CiFailureExcerpt $PrNumber } else { '' }
        $known = Get-KnownReplayFailure $task $excerpt
        $combine = [bool]$known.Available
        $current = ([string](& git -C $script:RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
        if ($current -ne $branch) {
            & git -C $script:RepoRoot checkout --quiet $branch 2>$null | Out-Null
            if ($LASTEXITCODE -ne 0) {
                return [pscustomobject]@{ Ok = $false; Reason = ("git checkout {0} failed" -f $branch) }
            }
        }
        $ff = Sync-LaneBranchFastForward $branch
        if (-not $ff.Ok) {
            return [pscustomobject]@{ Ok = $false; Reason = $ff.Message }
        }
        $preMergeTip = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet ("refs/heads/{0}" -f $branch) 2>$null) | Select-Object -First 1) ?? '').Trim()
        $runnerMerge = Merge-OriginMainIntoBranch $branch -LeaveConflict
        if (-not $runnerMerge.Ok -and -not $runnerMerge.Conflict) {
            return [pscustomobject]@{ Ok = $false; Reason = [string]$runnerMerge.Detail }
        }
        if ($runnerMerge.Conflict -and @($runnerMerge.Paths).Count -gt 0) {
            $briefPaths = @($runnerMerge.Paths)
        }
        if (-not $combine -and $runnerMerge.Ok) {
            $mergedSubjects = @(Get-BranchCommitSubjects $branch)
            $missingMerge = @(Get-MissingReplayCommits -ReviewedCommits $reviewedCommits -Replayed $mergedSubjects)
            if ($missingMerge.Count -gt 0) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = ('reviewed commits missing after merge: {0}' -f ($missingMerge -join '; ')) }
            }
            $mergeCheck = Get-ReplayMergeCheck $branch
            if (-not $mergeCheck.Ok -and -not $mergeCheck.Conflict) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = ('could not verify the merge with origin/main: {0}' -f $mergeCheck.Message) }
            }
            if ($mergeCheck.Conflict) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                $stillConflicting = @($mergeCheck.Paths)
                if ($attempt -lt $maxAttempts) {
                    $briefPaths = $stillConflicting
                    Write-RunnerLog ('    PR #{0}: replay conflicts with refreshed origin/main in {1}; race retry {2}/{3}' -f $PrNumber, ($stillConflicting -join ', '), $attempt, $raceBound)
                    continue
                }
                return [pscustomobject]@{ Ok = $false; Reason = ('replay still conflicts with origin/main after {0} attempt(s): {1}' -f $maxAttempts, ($stillConflicting -join ', ')) }
            }
            $pushOutput = @(& git -C $script:RepoRoot push origin $branch 2>&1)
            if ($LASTEXITCODE -eq 0) {
                return [pscustomobject]@{
                    Ok          = $true
                    Reason      = 'conflict repair succeeded'
                    FixApplied  = $false
                    Fingerprint = [string]$known.Fingerprint
                    BaseMainTip = [string]$mergeCheck.MainTip
                }
            }
            $firstPushError = ($pushOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ } | Select-Object -First 1)
            if (-not $firstPushError) { $firstPushError = 'no output' }
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = ('push failed: {0}' -f $firstPushError) }
        }
        $brief = Build-ArchitectConflictRepairBrief $task $PrNumber $briefPaths $replaySource ([string]$known.Excerpt) $combine
        if (-not (Test-ArchitectConflictRepairBrief $brief)) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = 'conflict-repair brief is not the task-architect delivery-repair brief' }
        }
        $denied = @(Get-ConflictRepairDeniedTools)
        $result = Invoke-Claude $brief $timeout $TaskId 0 'acceptEdits' $denied 'task-architect' 'repair'
        Write-ProcessOutput $result
        Write-Tail $result.Stdout
        if ($result.TimedOut) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = $result.Reason }
        }
        if ($result.ExitCode -ne 0) {
            $firstError = ($result.Stderr -split "`r?`n" | Where-Object { $_ } | Select-Object -First 1)
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = ("repair architect exited {0}: {1}" -f $result.ExitCode, $firstError) }
        }
        $mergeHead = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet MERGE_HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
        if ($mergeHead) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = 'repair architect left the merge uncommitted (MERGE_HEAD present)' }
        }
        # A zero exit is not proof the replay kept the reviewed commits. Require
        # a non-empty replayed range that still contains every pre-repair subject.
        $replayedSubjects = @(Get-BranchCommitSubjects $branch)
        if ($replayedSubjects.Count -eq 0) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = 'reviewed commits missing after replay (branch has no commits over origin/main)' }
        }
        $missing = @(Get-MissingReplayCommits -ReviewedCommits $reviewedCommits -Replayed $replayedSubjects)
        if ($missing.Count -gt 0) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = ('reviewed commits missing after replay: {0}' -f ($missing -join '; ')) }
        }
        $fixApplied = $false
        if (-not $combine) {
            $tip = ([string](& git -C $script:RepoRoot rev-parse --verify --quiet $branch 2>$null)).Trim()
            if (-not $tip) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = 'task branch has no tip after conflict repair' }
            }
            if (-not (Test-CommitIsMerge $tip)) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = 'conflict repair must end at the merge commit; extra commits are not allowed' }
            }
            if (-not (Test-MergeSecondParentIsOriginMain $tip)) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = 'conflict repair tip must be a merge of origin/main' }
            }
            $tipParentsRaw = ([string](@(& git -C $script:RepoRoot rev-list --parents -n 1 $tip 2>$null) | Select-Object -First 1) ?? '').Trim()
            $tipParentFields = @($tipParentsRaw -split '\s+' | Where-Object { $_ })
            if ($tipParentFields.Count -ne 3 -or $tipParentFields[1] -ne $preMergeTip) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = 'conflict repair merge must be on top of the pre-merge tip' }
            }
        }
        if ($combine) {
            $tip = ([string](& git -C $script:RepoRoot rev-parse --verify --quiet $branch 2>$null)).Trim()
            $replayedTip = ''
            $tipSubject = ''
            $replayTipSubject = ''
            if ($tip) {
                $replayedTip = ([string](& git -C $script:RepoRoot rev-parse --verify --quiet ("{0}^" -f $tip) 2>$null)).Trim()
                $tipSubject = ([string](& git -C $script:RepoRoot log -1 --format=%s $tip 2>$null)).Trim()
            }
            if ($replayedTip) {
                $replayTipSubject = ([string](& git -C $script:RepoRoot log -1 --format=%s $replayedTip 2>$null)).Trim()
            }
            $fixPaths = @()
            if ($replayedTip -and $tip) {
                $fixPaths = @(Get-CombinedReplayFixPaths $replayedTip $tip)
            }
            $treeClean = ((@(& git -C $script:RepoRoot status --porcelain --untracked-files=no 2>$null) | Where-Object { $_ }).Count -eq 0)
            $headBranch = ([string](& git -C $script:RepoRoot symbolic-ref --short -q HEAD 2>$null)).Trim()
            $headOnTaskBranch = ($headBranch -eq $branch)
            $commitExists = [bool]$tip
            $oldTipIsAncestor = $false
            if ($replayedTip -and $tip) {
                & git -C $script:RepoRoot merge-base --is-ancestor $replayedTip $tip 2>$null
                $oldTipIsAncestor = ($LASTEXITCODE -eq 0)
            }
            $replayedRange = @(Get-BranchCommitSubjects $replayedTip)
            $effectiveReviewedSubjects = @($reviewedCommits | Where-Object { ($replayedRange -contains $_.Subject) -or -not (Test-CommitUpstreamSubsumed $_.Sha) } | ForEach-Object { $_.Subject })
            $refusal = Get-CombinedReplayFixRefusal $task $tip $replayedTip $tipSubject $replayTipSubject $effectiveReviewedSubjects $replayedRange $fixPaths $treeClean $commitExists $oldTipIsAncestor $headOnTaskBranch $preMergeTip
            if ($refusal) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = ('combined replay fix refused: {0}' -f $refusal) }
            }
            $gateResult = Invoke-TriageFixGate $tip -Paths $fixPaths
            if (-not $gateResult.Ok) {
                [void](Restore-LaneBranchTip $branch $preMergeTip)
                return [pscustomobject]@{ Ok = $false; Reason = ('combined replay fix gate failed: {0}' -f $gateResult.Message) }
            }
            $fixApplied = $true
        }
        # origin/main can advance while the replay agent runs. Re-fetch and
        # verify the replayed branch still merges cleanly with the refreshed
        # origin/main before the leased push; a conflict is a race, so retry the
        # replay within the same repair cycle instead of spending another
        # repair attempt.
        $mergeCheck = Get-ReplayMergeCheck $branch
        if (-not $mergeCheck.Ok -and -not $mergeCheck.Conflict) {
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = ('could not verify the replay merges with origin/main: {0}' -f $mergeCheck.Message) }
        }
        if ($mergeCheck.Conflict) {
            $stillConflicting = @($mergeCheck.Paths)
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            if ($attempt -lt $maxAttempts) {
                $briefPaths = $stillConflicting
                Write-RunnerLog ('    PR #{0}: replay conflicts with refreshed origin/main in {1}; race retry {2}/{3}' -f $PrNumber, ($stillConflicting -join ', '), $attempt, $raceBound)
                continue
            }
            return [pscustomobject]@{ Ok = $false; Reason = ('replay still conflicts with origin/main after {0} attempt(s): {1}' -f $maxAttempts, ($stillConflicting -join ', ')) }
        }
        if (Sync-TaskReplayProgress $TaskId) {
            Write-RunnerLog ('    task {0}: re-recorded the replayed fixture/tip commits' -f $TaskId)
        }
        $pushOutput = @(& git -C $script:RepoRoot push origin $branch 2>&1)
        if ($LASTEXITCODE -ne 0) {
            $firstPushError = ($pushOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ } | Select-Object -First 1)
            if (-not $firstPushError) { $firstPushError = 'no output' }
            [void](Restore-LaneBranchTip $branch $preMergeTip)
            return [pscustomobject]@{ Ok = $false; Reason = ('push failed: {0}' -f $firstPushError) }
        }
        if ($fixApplied) {
            $short = $tip.Substring(0, [Math]::Min(12, $tip.Length))
            Add-DeliveryProgress $TaskId 'triage-fix' ('combined repair fix {0}: {1}' -f $short, [string]$known.Fingerprint) @{
                commit = $tip
                gate   = 'gate pass'
                paths  = @($fixPaths)
            }
        }
        [pscustomobject]@{
            Ok          = $true
            Reason      = if ($fixApplied) { 'conflict repair plus known-failure fix succeeded' } else { 'conflict repair succeeded' }
            FixApplied  = $fixApplied
            Fingerprint = [string]$known.Fingerprint
            BaseMainTip = [string]$mergeCheck.MainTip
        }
        return
    }
}

# True when origin/main advanced since the origin/main tip the last successful
# conflict repair was verified against. Missing tips are not a race.
function Test-ConflictRepairRace([string]$RepairedMainTip, [string]$CurrentMainTip) {
    if (-not $RepairedMainTip -or -not $CurrentMainTip) { return $false }
    return ($RepairedMainTip.Trim() -ne $CurrentMainTip.Trim())
}

# Decide how a verified conflict consumes the repair budget. A race (origin/main
# advanced during the check wait since the last successful repair) re-runs the
# replay without spending a normal attempt while the race-retry bound remains.
# Past the bound, or for a non-race conflict, it consumes an attempt or is
# exhausted. Pure; the runner applies the returned counters.
function Get-ConflictRepairBudgetDecision {
    param(
        [int]$Used = 0,
        [int]$Limit = 0,
        [bool]$IsRace = $false,
        [int]$RaceRetriesUsed = 0,
        [int]$RaceBound = 2
    )
    if ($Limit -le 0) {
        return [pscustomobject]@{ Action = 'exhausted'; Used = $Used; RaceRetriesUsed = $RaceRetriesUsed }
    }
    if ($IsRace -and $RaceRetriesUsed -lt $RaceBound) {
        return [pscustomobject]@{ Action = 'race-retry'; Used = $Used; RaceRetriesUsed = $RaceRetriesUsed + 1 }
    }
    if ($Used -ge $Limit) {
        return [pscustomobject]@{ Action = 'exhausted'; Used = $Used; RaceRetriesUsed = $RaceRetriesUsed }
    }
    return [pscustomobject]@{ Action = 'attempt'; Used = $Used + 1; RaceRetriesUsed = $RaceRetriesUsed }
}

# Apply a conflict-repair budget decision to the runner's repair state and
# record the origin/main tip a successful repair was verified against. A race
# retry leaves Used unchanged and increments RaceRetriesUsed; a non-race or a
# race past the bound consumes an attempt; an exhausted budget changes nothing.
# Idempotent for an already-applied decision so the cycle can call it before
# the repair for the counters and after success for the verified main tip.
# Pure; the runner writes the returned state.
function Get-ConflictRepairStateUpdate {
    param(
        [pscustomobject]$Decision,
        [int]$Used = 0,
        [int]$RaceRetriesUsed = 0,
        [bool]$RepairOk = $false,
        [string]$BaseMainTip = ''
    )
    $nextUsed = if ($Decision.Action -eq 'attempt') { [int]$Decision.Used } else { $Used }
    $nextRace = if ($Decision.Action -eq 'race-retry') { [int]$Decision.RaceRetriesUsed } else { $RaceRetriesUsed }
    $nextMainTip = if ($RepairOk -and $BaseMainTip) { $BaseMainTip } else { '' }
    [pscustomobject]@{
        Action          = [string]$Decision.Action
        Used            = $nextUsed
        RaceRetriesUsed = $nextRace
        BaseMainTip     = $nextMainTip
    }
}

function Invoke-ConflictRepairCycle([string]$TaskId, [string]$PrNumber) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return 'task missing' }
    $limit = Get-ConflictRepairAttempts $queue
    $paths = @(Get-ConflictingPaths ([string]$task.branch))
    if ($paths.Count -eq 0) {
        $unverified = 'PR #{0} mergeability reported a conflict but no local paths were found' -f $PrNumber
        Add-DeliveryProgress $TaskId 'pr-conflict-unverified' $unverified
        Write-RunnerLog ('    PR #{0}: mergeability reported a conflict but the local merge-tree found no paths; not spending a repair attempt' -f $PrNumber)
        Start-Sleep -Seconds $script:MergeConflictPollSeconds
        return 'conflict-unverified'
    }
    $pathText = $paths -join ', '
    $detail = 'PR #{0} conflicts with origin/main in: {1}' -f $PrNumber, $pathText
    Add-DeliveryProgress $TaskId 'pr-conflict' $detail
    & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
    $currentMain = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet origin/main 2>$null) | Select-Object -First 1) ?? '').Trim()
    $isRace = Test-ConflictRepairRace ([string]$script:ConflictRepairMainTip) $currentMain
    $raceBound = [int]$script:ConflictRepairRaceRetries
    $decision = Get-ConflictRepairBudgetDecision -Used ([int]$script:ConflictRepairsUsed) -Limit $limit -IsRace $isRace -RaceRetriesUsed ([int]$script:ConflictRepairRaceRetriesUsed) -RaceBound $raceBound
    $state = Get-ConflictRepairStateUpdate -Decision $decision -Used ([int]$script:ConflictRepairsUsed) -RaceRetriesUsed ([int]$script:ConflictRepairRaceRetriesUsed)
    if ($state.Action -eq 'exhausted') {
        $message = 'conflict repair attempts exhausted ({0}); {1}' -f $limit, $detail
        Add-DeliveryProgress $TaskId 'pr-repair' $message
        Write-RunnerLog ('    PR #{0}: {1}' -f $PrNumber, $message)
        return $message
    }
    $raceRetry = ($state.Action -eq 'race-retry')
    if ($raceRetry) {
        $script:ConflictRepairRaceRetriesUsed = $state.RaceRetriesUsed
        $raceLabel = 'PR #{0} conflict repair race retry {1}/{2} (origin/main advanced since the last repair)' -f $PrNumber, $state.RaceRetriesUsed, $raceBound
        Write-RunnerLog ('    {0} for {1}' -f $raceLabel, $pathText)
        Add-DeliveryProgress $TaskId 'pr-repair' ($raceLabel + ': ' + $pathText)
    } else {
        $script:ConflictRepairsUsed = $state.Used
        Write-RunnerLog ('    PR #{0}: conflict repair {1}/{2} for {3}' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $pathText)
    }
    $result = Invoke-ArchitectConflictRepair $TaskId $PrNumber $paths
    $summary = if ($result.Ok) {
        $base = if ($result.PSObject.Properties['FixApplied'] -and $result.FixApplied) { 'pushed a replay plus the known failure fix' } else { 'pushed a replay of the reviewed commits' }
        if ($result.PSObject.Properties['Fingerprint'] -and $result.Fingerprint) { $base + ' (fp ' + $result.Fingerprint + ')' } else { $base }
    } else {
        $result.Reason
    }
    if ($raceRetry) {
        Add-DeliveryProgress $TaskId 'pr-repair' ('PR #{0} race retry {1}/{2}: {3}' -f $PrNumber, $script:ConflictRepairRaceRetriesUsed, $raceBound, $summary)
        Write-RunnerLog ('    PR #{0}: race retry {1}/{2} - {3} (log: {4})' -f $PrNumber, $script:ConflictRepairRaceRetriesUsed, $raceBound, $summary, $script:LogPath)
    } else {
        Add-DeliveryProgress $TaskId 'pr-repair' ('PR #{0} repair {1}/{2}: {3}' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $summary)
        Write-RunnerLog ('    PR #{0}: repair {1}/{2} - {3} (log: {4})' -f $PrNumber, $script:ConflictRepairsUsed, $limit, $summary, $script:LogPath)
    }
    if ($result.Ok) {
        $baseTip = if ($result.PSObject.Properties['BaseMainTip']) { [string]$result.BaseMainTip } else { '' }
        $final = Get-ConflictRepairStateUpdate -Decision $decision -Used ([int]$script:ConflictRepairsUsed) -RaceRetriesUsed ([int]$script:ConflictRepairRaceRetriesUsed) -RepairOk $true -BaseMainTip $baseTip
        $script:ConflictRepairsUsed = $final.Used
        $script:ConflictRepairRaceRetriesUsed = $final.RaceRetriesUsed
        if ($final.BaseMainTip) { $script:ConflictRepairMainTip = $final.BaseMainTip }
        return $null
    }
    return $summary
}

# The identity a commit keeps across an amend: its parent set and subject. An
# amend changes only the tree and the commit id, so a remote-only commit with a
# local counterpart under this key is an earlier version of reviewed work, not
# a commit the local branch would drop.
function Get-CommitRewriteKey([string]$Commit, [string]$RepoRoot = $script:RepoRoot) {
    if (-not $Commit) { return '' }
    $line = @(& git -C $RepoRoot show -s --format='%P%x09%s' $Commit 2>$null | Select-Object -First 1)
    ([string]$line).Trim()
}

# The subject a commit keeps across a cherry-pick replay. A replay rewrites the
# parent set, so the amend key cannot match; the runner's replay verification
# compares subjects, so a local-only commit with the same subject is the
# replayed counterpart of a remote-only one.
function Get-CommitSubject([string]$Commit) {
    if (-not $Commit) { return '' }
    $line = @(& git -C $script:RepoRoot show -s --format='%s' $Commit 2>$null | Select-Object -First 1)
    ([string]$line).Trim()
}

# Map a commit recorded before the runner rewrote the branch to its replayed
# counterpart. A commit that is still an ancestor of the new tip is unchanged.
# A replay rewrites the parent set but keeps the subject, so match exactly one
# commit in origin/main..<new-tip> by subject; zero or several matches leave it
# unresolved so the delivery guards fail closed.
function Get-ReplayedCommit([string]$Commit, [string]$NewTip) {
    if ([string]::IsNullOrWhiteSpace($Commit) -or [string]::IsNullOrWhiteSpace($NewTip)) { return '' }
    $old = $Commit.Trim()
    & git -C $script:RepoRoot merge-base --is-ancestor $old $NewTip 2>$null
    if ($LASTEXITCODE -eq 0) { return $old }
    if ($LASTEXITCODE -ne 1) { return '' }
    $subject = Get-CommitSubject $old
    $output = @(& git -C $script:RepoRoot log --format='%H%x09%s' "origin/main..$NewTip" 2>$null)
    if ($LASTEXITCODE -ne 0) { return '' }
    $hits = @()
    if ($subject) {
        foreach ($line in $output) {
            $text = ([string]$line).Trim()
            if (-not $text) { continue }
            $parts = $text -split "`t", 2
            if ($parts.Count -lt 2) { continue }
            if ($parts[1].Trim() -eq $subject) { $hits += $parts[0].Trim() }
        }
        if ($hits.Count -eq 1) { return $hits[0] }
    }
    $wantPatch = Get-DeliveryCommitPatchId $old
    if (-not $wantPatch) { return '' }
    $patchHits = @()
    foreach ($line in $output) {
        $text = ([string]$line).Trim()
        if (-not $text) { continue }
        $sha = ($text -split "`t", 2)[0].Trim()
        if (-not $sha) { continue }
        if ((Get-DeliveryCommitPatchId $sha) -eq $wantPatch) { $patchHits += $sha }
    }
    if ($patchHits.Count -eq 1) { return $patchHits[0] }
    ''
}

function Get-DeliveryCommitPatchId([string]$Commit) {
    if (-not $Commit) { return '' }
    $idLine = @(& git -C $script:RepoRoot show --no-color $Commit 2>$null | & git -C $script:RepoRoot patch-id --stable 2>$null)
    if ($LASTEXITCODE -ne 0 -or $idLine.Count -eq 0) { return '' }
    $parts = (([string]$idLine[0]).Trim() -split '\s+')
    if ($parts.Count -lt 1) { return '' }
    return $parts[0]
}

# Runner-owned catch-up with origin/main. Merge keeps existing commit SHAs,
# including the recorded fixture commit, as ancestors. A conflict is aborted
# unless -LeaveConflict is set, in which case MERGE_HEAD stays for the
# delivery-conflict-repair agent to resolve. No origin remote is a skip; a
# configured origin whose fetch or origin/main resolution fails is an error.
function Merge-OriginMainIntoBranch([string]$Branch, [switch]$LeaveConflict) {
    if (-not $Branch) {
        return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = 'task branch missing'; Paths = @(); Merged = $false }
    }
    if ($Branch -eq 'main') {
        return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = 'refusing to merge origin/main into main'; Paths = @(); Merged = $false }
    }
    $remotesOut = @(& git -C $script:RepoRoot remote 2>$null)
    if ($LASTEXITCODE -ne 0) {
        return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = 'git remote failed'; Paths = @(); Merged = $false }
    }
    $remotes = @($remotesOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($remotes -notcontains 'origin') {
        return [pscustomobject]@{ Ok = $true; Conflict = $false; Detail = ''; Paths = @(); Merged = $false }
    }
    $fetchOutput = @(& git -C $script:RepoRoot fetch --quiet origin 2>&1)
    if ($LASTEXITCODE -ne 0) {
        $fetchError = ((@($fetchOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = ("git fetch origin failed: {0}" -f $fetchError); Paths = @(); Merged = $false }
    }
    $mainOut = @(& git -C $script:RepoRoot rev-parse --verify --quiet 'origin/main^{commit}' 2>$null)
    $mainTip = if ($mainOut.Count -gt 0 -and $null -ne $mainOut[0]) { ([string]$mainOut[0]).Trim() } else { '' }
    if (-not $mainTip) {
        return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = 'could not resolve origin/main'; Paths = @(); Merged = $false }
    }
    $current = ([string](& git -C $script:RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    if ($current -ne $Branch) {
        & git -C $script:RepoRoot checkout --quiet $Branch 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            return [pscustomobject]@{ Ok = $false; Conflict = $false; Detail = ("git checkout {0} failed" -f $Branch); Paths = @(); Merged = $false }
        }
    }
    & git -C $script:RepoRoot merge-base --is-ancestor $mainTip HEAD 2>$null
    if ($LASTEXITCODE -eq 0) {
        return [pscustomobject]@{ Ok = $true; Conflict = $false; Detail = ''; Paths = @(); Merged = $false }
    }
    $before = ([string](& git -C $script:RepoRoot rev-parse HEAD 2>$null)).Trim()
    $merge = @(& git -C $script:RepoRoot merge --no-ff --no-edit origin/main 2>&1)
    if ($LASTEXITCODE -eq 0) {
        $after = ([string](& git -C $script:RepoRoot rev-parse HEAD 2>$null)).Trim()
        return [pscustomobject]@{
            Ok = $true; Conflict = $false; Merged = ($after -ne $before); Paths = @()
            Detail = ("merged origin/main into {0}" -f $Branch)
        }
    }
    $paths = @(& git -C $script:RepoRoot diff --name-only --diff-filter=U 2>$null | Where-Object { $_ })
    $mergeError = ((@($merge | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
    if ($paths.Count -gt 0) {
        if (-not $LeaveConflict) {
            & git -C $script:RepoRoot merge --abort 2>$null | Out-Null
        }
        return [pscustomobject]@{
            Ok = $false; Conflict = $true; Merged = $false; Paths = $paths
            Detail = ("merge of origin/main conflicts in: {0}" -f ($paths -join ', '))
        }
    }
    & git -C $script:RepoRoot merge --abort 2>$null | Out-Null
    return [pscustomobject]@{ Ok = $false; Conflict = $false; Merged = $false; Paths = @(); Detail = ("git merge origin/main failed: {0}" -f $mergeError) }
}

# Restore the lane's task branch to a pre-merge tip after a failed runner merge
# or push. Only touches the task branch when it is checked out and is not main.
function Restore-LaneBranchTip([string]$Branch, [string]$Tip) {
    if (-not $Branch -or -not $Tip) { return $false }
    if ($Branch -eq 'main') { return $false }
    $current = ([string](& git -C $script:RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    if ($current -ne $Branch) { return $false }
    $mergeHead = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet MERGE_HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
    if ($mergeHead) {
        & git -C $script:RepoRoot merge --abort 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) {
            Write-RunnerLog ('    restore {0} to {1} failed: git merge --abort exited {2}' -f $Branch, $Tip.Substring(0, [Math]::Min(12, $Tip.Length)), $LASTEXITCODE)
            return $false
        }
    }
    $headNow = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet HEAD 2>$null) | Select-Object -First 1) ?? '').Trim()
    if ($headNow -eq $Tip) { return $true }
    $dirty = @(& git -C $script:RepoRoot status --porcelain --untracked-files=no 2>$null | Where-Object { $_ })
    if ($dirty.Count -gt 0) {
        Write-RunnerLog ('    restore {0} to {1} skipped: working tree has uncommitted changes' -f $Branch, $Tip.Substring(0, [Math]::Min(12, $Tip.Length)))
        return $false
    }
    & git -C $script:RepoRoot reset --hard $Tip 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Write-RunnerLog ('    restore {0} to {1} failed: git reset --hard exited {2}' -f $Branch, $Tip.Substring(0, [Math]::Min(12, $Tip.Length)), $LASTEXITCODE)
        return $false
    }
    return $true
}

# Fast-forward the lane's task branch to origin/<branch> when it is behind,
# before the runner's catch-up merge of origin/main. Refuses main or a HEAD on
# another branch.
function Sync-LaneBranchFastForward([string]$Branch) {
    if (-not $Branch) { return [pscustomobject]@{ Ok = $false; Message = 'task branch missing'; FastForwarded = $false } }
    if ($Branch -eq 'main') { return [pscustomobject]@{ Ok = $false; Message = 'refusing to fast-forward main'; FastForwarded = $false } }
    $current = ([string](& git -C $script:RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
    if ($current -ne $Branch) {
        return [pscustomobject]@{ Ok = $false; Message = ("refusing to fast-forward {0}: HEAD is '{1}'" -f $Branch, $current); FastForwarded = $false }
    }
    $remotesOut = @(& git -C $script:RepoRoot remote 2>$null)
    if ($LASTEXITCODE -ne 0) {
        return [pscustomobject]@{ Ok = $false; Message = 'git remote failed'; FastForwarded = $false }
    }
    $remotes = @($remotesOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($remotes -notcontains 'origin') {
        return [pscustomobject]@{ Ok = $true; Message = ''; FastForwarded = $false }
    }
    & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        return [pscustomobject]@{ Ok = $false; Message = 'git fetch origin failed'; FastForwarded = $false }
    }
    $state = Get-DeliveryPushState $Branch
    if ($state.Kind -ne 'behind') {
        return [pscustomobject]@{ Ok = $true; Message = ''; FastForwarded = $false }
    }
    $pull = @(& git -C $script:RepoRoot pull --ff-only origin $Branch 2>&1)
    if ($LASTEXITCODE -ne 0) {
        $pullError = ((@($pull | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return [pscustomobject]@{ Ok = $false; Message = ("the local branch is behind origin/{0} and cannot fast-forward: {1}" -f $Branch, $pullError); FastForwarded = $false }
    }
    [pscustomobject]@{ Ok = $true; Message = ''; FastForwarded = $true }
}

# Re-record the progress SHAs a runner replay rewrote. Pure: no git or queue IO.
# fixture-committed/fixture_committed, triage-fix, review-fix-done, and pr-link
# commits move to their mapped replayed commit; only the last reviewer-start tip (the
# snapshot the delivery guard reads) moves to the new branch tip when its SHA
# was rewritten. Earlier reviewer-start snapshots and anything not in the map
# stay untouched.
function Update-TaskReplayRecords($Task, [hashtable]$CommitMap, [string]$NewTip) {
    if ($null -eq $Task -or -not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $false }
    if ($null -eq $CommitMap) { $CommitMap = @{} }
    $entries = @($Task.progress)
    $lastReviewerIndex = -1
    for ($i = $entries.Count - 1; $i -ge 0; $i--) {
        $candidate = $entries[$i]
        if ($null -eq $candidate) { continue }
        $candidateName = ''
        if ($candidate.PSObject.Properties['event'] -and $null -ne $candidate.event) { $candidateName = ([string]$candidate.event).Trim() }
        if ($candidateName -eq 'reviewer-start') { $lastReviewerIndex = $i; break }
    }
    $changed = $false
    for ($i = 0; $i -lt $entries.Count; $i++) {
        $entry = $entries[$i]
        if ($null -eq $entry) { continue }
        $eventName = ''
        if ($entry.PSObject.Properties['event'] -and $null -ne $entry.event) { $eventName = ([string]$entry.event).Trim() }
        if ($eventName -eq 'fixture-committed' -or $eventName -eq 'fixture_committed' -or $eventName -eq 'triage-fix' -or $eventName -eq 'review-fix-done' -or $eventName -eq 'pr-link') {
            if (-not $entry.PSObject.Properties['commit']) { continue }
            $old = ([string]$entry.commit).Trim()
            if (-not $old -or -not $CommitMap.ContainsKey($old)) { continue }
            $mapped = [string]$CommitMap[$old]
            if (-not $mapped -or $mapped -eq $old) { continue }
            $entry.commit = $mapped
            $changed = $true
            continue
        }
        if ($i -eq $lastReviewerIndex -and $eventName -eq 'reviewer-start') {
            if (-not $entry.PSObject.Properties['tip']) { continue }
            $old = ([string]$entry.tip).Trim()
            if (-not $old -or -not $CommitMap.ContainsKey($old)) { continue }
            if ([string]::IsNullOrWhiteSpace($NewTip) -or $NewTip -eq $old) { continue }
            $entry.tip = $NewTip
            $changed = $true
        }
    }
    $changed
}

# Map the task's recorded fixture/reviewer/triage-fix/review-fix SHAs to their
# replayed counterparts at $Tip. Pure: no queue IO; git reads only. A missing or
# ambiguous subject match is left out so the guards fail closed.
function Get-TaskReplayCommitMap($Task, [string]$Tip) {
    $map = @{}
    if ($null -eq $Task -or [string]::IsNullOrWhiteSpace($Tip)) { return $map }
    if (-not $Task.PSObject.Properties['progress'] -or -not $Task.progress) { return $map }
    $recorded = @()
    foreach ($entry in @($Task.progress)) {
        if ($null -eq $entry) { continue }
        $eventName = ''
        if ($entry.PSObject.Properties['event'] -and $null -ne $entry.event) { $eventName = ([string]$entry.event).Trim() }
        if ($eventName -eq 'fixture-committed' -or $eventName -eq 'fixture_committed' -or $eventName -eq 'triage-fix' -or $eventName -eq 'review-fix-done' -or $eventName -eq 'pr-link') {
            if ($entry.PSObject.Properties['commit']) {
                $sha = ([string]$entry.commit).Trim()
                if ($sha) { $recorded += $sha }
            }
        } elseif ($eventName -eq 'reviewer-start') {
            if ($entry.PSObject.Properties['tip']) {
                $sha = ([string]$entry.tip).Trim()
                if ($sha) { $recorded += $sha }
            }
        }
    }
    foreach ($sha in @($recorded | Select-Object -Unique)) {
        try {
            $mapped = Get-ReplayedCommit $sha $Tip
        } catch { $mapped = '' }
        if ($mapped -and $mapped -ne $sha) { $map[$sha] = $mapped }
    }
    $map
}

# Re-record the task's fixture/reviewer/triage-fix/review-fix SHAs after a
# runner replay rewrote the branch. A failed resolution leaves the SHA stale so
# the guards fail closed instead of breaking delivery.
function Sync-TaskReplayProgress([string]$TaskId) {
    $lock = $null
    try {
        $lock = Enter-QueueLock
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if (-not $task) { return $false }
        $branch = ''
        if ($task.PSObject.Properties['branch']) { $branch = ([string]$task.branch).Trim() }
        $tip = Get-TaskBranchTip $branch
        if ([string]::IsNullOrWhiteSpace($tip)) { return $false }
        $map = Get-TaskReplayCommitMap $task $tip
        if ($map.Count -eq 0) { return $false }
        if (Update-TaskReplayRecords $task $map $tip) {
            Save-Queue $queue
            return $true
        }
        $false
    } catch {
        $false
    } finally {
        if ($null -ne $lock) { $lock.Dispose() }
    }
}

# A retried delivery can resume with a local branch that is already a replay of
# the pushed remote tip but with stale recorded SHAs (for example when an
# earlier conflict-repair push failed, or when the architect replayed the
# branch during a review-fix round and recorded the reviewer-start at the
# replayed tip). Re-record the progress before the delivery guards run when the
# local branch is a `replayed` tip of the pushed branch AND either the last
# reviewer-start tip equals the branch tip (the reviewer reviewed the current
# tip) or the progress carries a runner-recorded replay marker after the last
# reviewer-start. A missing marker when the tip advanced past the
# reviewer-start, a missing origin remote, or a non-replayed state is a no-op,
# so a manual rebase or amend after review is not re-recorded.
function Sync-ReplayedTaskProgress([string]$TaskId) {
    try {
        $queue = Read-Queue
        $task = Find-Task $queue $TaskId
        if (-not $task) { return $false }
        $branch = ''
        if ($task.PSObject.Properties['branch']) { $branch = ([string]$task.branch).Trim() }
        if (-not $branch) { return $false }
        $tip = Get-TaskBranchTip $branch
        if ([string]::IsNullOrWhiteSpace($tip)) { return $false }
        $recordedTip = ''
        $lastReviewerIndex = -1
        $entries = @()
        if ($task.PSObject.Properties['progress'] -and $task.progress) {
            $entries = @($task.progress)
            for ($i = 0; $i -lt $entries.Count; $i++) {
                $entry = $entries[$i]
                if ($null -eq $entry) { continue }
                $eventName = ''
                if ($entry.PSObject.Properties['event'] -and $null -ne $entry.event) { $eventName = ([string]$entry.event).Trim() }
                if ($eventName -eq 'reviewer-start') {
                    $lastReviewerIndex = $i
                    $recordedTip = ''
                    if ($entry.PSObject.Properties['tip'] -and $null -ne $entry.tip) {
                        $recordedTip = ([string]$entry.tip).Trim()
                    }
                }
            }
        }
        if (-not $recordedTip) { return $false }
        # When the last reviewer-start tip equals the branch tip, the reviewer
        # reviewed the current tip, so a stale fixture/review-fix SHA can be
        # re-recorded without a runner replay marker. Otherwise, only a
        # runner-recorded replay marker after the last reviewer-start
        # authorizes re-recording. A manual rebase or amend also classifies as
        # `replayed` but carries no marker, so its stale SHAs still fail closed.
        if ($recordedTip -ne $tip) {
            $replayMarker = $false
            for ($i = $lastReviewerIndex + 1; $i -lt $entries.Count; $i++) {
                $entry = $entries[$i]
                if ($null -eq $entry) { continue }
                $eventName = ''
                if ($entry.PSObject.Properties['event'] -and $null -ne $entry.event) { $eventName = ([string]$entry.event).Trim() }
                if ($eventName -eq 'pr-conflict' -or $eventName -eq 'pr-repair' -or $eventName -eq 'tip-replayed') {
                    $replayMarker = $true
                    break
                }
            }
            if (-not $replayMarker) { return $false }
        }
        & git -C $script:RepoRoot fetch --quiet origin 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { return $false }
        $state = Get-DeliveryPushState $branch
        if ($state.Kind -ne 'replayed') { return $false }
        return Sync-TaskReplayProgress $TaskId
    } catch {
        return $false
    }
}

# Remote commits whose patch already landed on origin/main. A replay
# cherry-picks such a commit empty and drops it, so it is upstream work, not
# work the local branch would drop. `git cherry` prints '-' for an
# upstream-equivalent commit and '+' otherwise.
function Get-UpstreamEquivalentCommits([string]$Tip) {
    if (-not $Tip) { return @() }
    $output = @(& git -C $script:RepoRoot cherry origin/main $Tip 2>$null)
    @($output | ForEach-Object {
        $line = ([string]$_).Trim()
        if ($line -match '^- ([0-9a-f]{7,64})$') { $Matches[1] }
    })
}

# Classify a rejected delivery push against the fetched origin/<branch>.
# `amended` means every remote-only commit has a local counterpart with the
# same parents and subject (the signature of a reviewed tip rewritten after the
# early PR push). `diverged` means at least one remote-only commit has no such
# counterpart and must never be forced over.
function Get-DeliveryPushState([string]$Branch) {
    $localTip = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet "refs/heads/$Branch" 2>$null) | Select-Object -First 1) ?? '').Trim()
    if (-not $localTip) {
        return [pscustomobject]@{ Kind = 'missing-local'; LocalTip = ''; RemoteTip = ''; LocalOnly = @(); RemoteOnly = @(); Unmatched = @() }
    }
    $remoteTip = ([string](@(& git -C $script:RepoRoot rev-parse --verify --quiet "refs/remotes/origin/$Branch" 2>$null) | Select-Object -First 1) ?? '').Trim()

    $state = {
        param([string]$Kind)
        [pscustomobject]@{
            Kind = $Kind; LocalTip = $localTip; RemoteTip = $remoteTip
            LocalOnly = @(); RemoteOnly = @(); Unmatched = @()
        }
    }
    if (-not $remoteTip) { return (& $state 'new') }
    if ($localTip -eq $remoteTip) { return (& $state 'up-to-date') }
    & git -C $script:RepoRoot merge-base --is-ancestor $localTip $remoteTip 2>$null
    if ($LASTEXITCODE -eq 0) { return (& $state 'behind') }
    & git -C $script:RepoRoot merge-base --is-ancestor $remoteTip $localTip 2>$null
    if ($LASTEXITCODE -eq 0) { return (& $state 'ahead') }

    $localOnly = @(& git -C $script:RepoRoot rev-list "$remoteTip..$localTip" 2>$null | Where-Object { $_ })
    $remoteOnly = @(& git -C $script:RepoRoot rev-list "$localTip..$remoteTip" 2>$null | Where-Object { $_ })
    $localKeys = @($localOnly | ForEach-Object { Get-CommitRewriteKey ([string]$_) })
    $remoteKeys = @($remoteOnly | ForEach-Object { Get-CommitRewriteKey ([string]$_) })
    # An unreadable signature is not a match: fail closed.
    $unmatched = @($remoteKeys | Where-Object { -not $_ -or ($localKeys -notcontains $_) })
    $kind = if ($remoteOnly.Count -gt 0 -and $unmatched.Count -eq 0) { 'amended' } else { 'diverged' }
    $unreplayed = @()
    if ($kind -eq 'diverged' -and $remoteOnly.Count -gt 0 -and $localOnly.Count -gt 0) {
        # A cherry-pick replay changes every parent, so the amend key cannot
        # match. Account for each remote-only commit by subject (the identity
        # the replay verification uses) or as an upstream-equivalent patch the
        # replay drops as an empty pick.
        $localSubjects = @($localOnly | ForEach-Object { Get-CommitSubject ([string]$_) } | Where-Object { $_ })
        $upstream = @(Get-UpstreamEquivalentCommits $remoteTip)
        $unreplayed = @($remoteOnly | Where-Object {
            $sha = [string]$_
            $subject = Get-CommitSubject $sha
            (-not $subject -or ($localSubjects -notcontains $subject)) -and ($upstream -notcontains $sha) -and (-not (Test-CommitUpstreamSubsumed $sha))
        })
        if ($unreplayed.Count -eq 0) { $kind = 'replayed' }
    }
    [pscustomobject]@{
        Kind = $kind; LocalTip = $localTip; RemoteTip = $remoteTip
        LocalOnly = $localOnly; RemoteOnly = $remoteOnly; Unmatched = $unmatched
        Unreplayed = $unreplayed
    }
}

function Invoke-PlainDeliveryPush([string]$Branch) {
    $output = @(& git -C $script:RepoRoot push -u origin $Branch 2>&1)
    [pscustomobject]@{
        Ok = ($LASTEXITCODE -eq 0)
        Error = ((@($output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
    }
}

function Push-BranchWithLease([string]$Branch, [string]$LeaseTip) {
    $lease = 'refs/heads/{0}:{1}' -f $Branch, $LeaseTip
    $output = @(& git -C $script:RepoRoot push "--force-with-lease=$lease" origin $Branch 2>&1)
    [pscustomobject]@{
        Ok = ($LASTEXITCODE -eq 0)
        Error = ((@($output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
    }
}

# Replace a pushed tip that a review fix amended locally. The runner merges
# origin/main into the amended tip so existing SHAs stay ancestors, then
# force-pushes under a lease on the fetched remote tip. If the merge conflicts,
# the amended tip itself is pushed unchanged so conflict repair can integrate
# main without dropping the reviewed work.
function Invoke-AmendedTipReplay([string]$Branch, $State, [string]$TaskId = '') {
    $reviewedTip = [string]$State.LocalTip
    $leaseTip = [string]$State.RemoteTip
    $merge = Merge-OriginMainIntoBranch $Branch
    if ($merge.Conflict) {
        $restore = Push-BranchWithLease $Branch $leaseTip
        if (-not $restore.Ok) {
            return [pscustomobject]@{ Ok = $false; Message = ("the reviewed tip conflicts with origin/main during merge and the fallback push failed: {0}" -f $restore.Error) }
        }
        return [pscustomobject]@{
            Ok = $true
            Detail = ("replaced the amended pushed tip {0}; the merge of origin/main conflicts, so conflict repair will integrate main" -f $leaseTip.Substring(0, [Math]::Min(12, $leaseTip.Length)))
        }
    }
    if (-not $merge.Ok) {
        return [pscustomobject]@{ Ok = $false; Message = [string]$merge.Detail }
    }
    & git -C $script:RepoRoot merge-base --is-ancestor $reviewedTip HEAD 2>$null
    if ($LASTEXITCODE -ne 0) {
        return [pscustomobject]@{ Ok = $false; Message = ("the amended tip {0} is not an ancestor after merging origin/main" -f $reviewedTip) }
    }

    if ($TaskId) {
        Add-DeliveryProgress $TaskId 'tip-replayed' ("merged origin/main into the amended tip to replace the pushed tip {0}" -f $leaseTip.Substring(0, [Math]::Min(12, $leaseTip.Length)))
    }
    $push = Push-BranchWithLease $Branch $leaseTip
    if (-not $push.Ok) {
        return [pscustomobject]@{ Ok = $false; Message = ('push failed (lease {0}): {1}' -f $leaseTip, $push.Error) }
    }
    [pscustomobject]@{
        Ok = $true
        Detail = ("merged origin/main into the amended tip and replaced the pushed tip {0}" -f $leaseTip.Substring(0, [Math]::Min(12, $leaseTip.Length)))
    }
}

# Push the reviewed branch, tolerating a pushed tip that a review fix rewrote
# after the early PR submission. A fast-forward or an up-to-date branch is
# retried; a local branch behind its remote ref is fast-forwarded; an amended
# tip is replayed. A genuine divergence is returned as a failure so no
# remote-only commit is ever dropped.
function Sync-DeliveryBranch([string]$Branch, [string]$TaskId = '') {
    $first = Invoke-PlainDeliveryPush $Branch
    if ($first.Ok) { return [pscustomobject]@{ Ok = $true; Detail = '' } }

    $fetchOutput = @(& git -C $script:RepoRoot fetch --quiet origin 2>&1)
    if ($LASTEXITCODE -ne 0) {
        $fetchError = ((@($fetchOutput | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return [pscustomobject]@{ Ok = $false; Message = ("git push {0} failed: {1}; git fetch origin failed: {2}" -f $Branch, $first.Error, $fetchError) }
    }

    $state = Get-DeliveryPushState $Branch
    switch ($state.Kind) {
        'up-to-date' { return [pscustomobject]@{ Ok = $true; Detail = '' } }
        'new' {
            $retry = Invoke-PlainDeliveryPush $Branch
            if ($retry.Ok) { return [pscustomobject]@{ Ok = $true; Detail = '' } }
            return [pscustomobject]@{ Ok = $false; Message = ("git push {0} failed: {1}" -f $Branch, $retry.Error) }
        }
        'ahead' {
            $retry = Invoke-PlainDeliveryPush $Branch
            if ($retry.Ok) { return [pscustomobject]@{ Ok = $true; Detail = '' } }
            return [pscustomobject]@{ Ok = $false; Message = ("git push {0} failed: {1}" -f $Branch, $retry.Error) }
        }
        'behind' {
            $current = ([string](& git -C $script:RepoRoot rev-parse --abbrev-ref HEAD 2>$null)).Trim()
            if ($current -ne $Branch) {
                return [pscustomobject]@{ Ok = $false; Message = ("refusing to fast-forward {0}: HEAD is '{1}'" -f $Branch, $current) }
            }
            $pull = @(& git -C $script:RepoRoot pull --ff-only origin $Branch 2>&1)
            if ($LASTEXITCODE -ne 0) {
                $pullError = ((@($pull | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
                return [pscustomobject]@{ Ok = $false; Message = ("the local branch is behind origin/{0} and cannot fast-forward: {1}" -f $Branch, $pullError) }
            }
            $retry = Invoke-PlainDeliveryPush $Branch
            if (-not $retry.Ok) {
                return [pscustomobject]@{ Ok = $false; Message = ("git push {0} failed after fast-forward: {1}" -f $Branch, $retry.Error) }
            }
            if ($TaskId) {
                Add-DeliveryProgress $TaskId 'tip-replayed' ("fast-forwarded {0} to origin/{0}" -f $Branch)
            }
            return [pscustomobject]@{ Ok = $true; Detail = ("fast-forwarded {0} to origin/{0}" -f $Branch) }
        }
        'amended' {
            $replay = Invoke-AmendedTipReplay $Branch $state $TaskId
            if ($replay.Ok) { return [pscustomobject]@{ Ok = $true; Detail = $replay.Detail } }
            return [pscustomobject]@{ Ok = $false; Message = $replay.Message }
        }
        'replayed' {
            # The local tip is a replay of the remote tip: its reviewed
            # commits already carry every remote-only subject. Re-replaying
            # would duplicate the conflict resolution, so replace the remote
            # tip with the replay under an explicit lease after confirming the
            # replay still carries the reviewed subjects.
            $commits = @(& git -C $script:RepoRoot rev-list "origin/main..$($state.LocalTip)" 2>$null | Where-Object { $_ })
            if ($commits.Count -eq 0) {
                return [pscustomobject]@{ Ok = $false; Message = ("the replayed tip {0} has no commits over origin/main" -f $state.LocalTip) }
            }
            $reviewedCommits = @(Get-BranchCommitRecords ([string]$state.RemoteTip))
            $replayedSubjects = @(Get-BranchCommitSubjects ([string]$state.LocalTip))
            $missing = @(Get-MissingReplayCommits -ReviewedCommits $reviewedCommits -Replayed $replayedSubjects)
            if ($missing.Count -gt 0) {
                return [pscustomobject]@{ Ok = $false; Message = ('the replayed tip drops reviewed commits: {0}' -f ($missing -join '; ')) }
            }
            if ($TaskId) {
                Add-DeliveryProgress $TaskId 'tip-replayed' ("replaying the pushed tip {0} with the replayed reviewed commits" -f $state.RemoteTip.Substring(0, [Math]::Min(12, $state.RemoteTip.Length)))
            }
            $push = Push-BranchWithLease $Branch ([string]$state.RemoteTip)
            if (-not $push.Ok) {
                return [pscustomobject]@{ Ok = $false; Message = ('push failed (lease {0}): {1}' -f $state.RemoteTip, $push.Error) }
            }
            return [pscustomobject]@{
                Ok = $true
                Detail = ("pushed the replayed reviewed commits and replaced the remote tip {0}" -f $state.RemoteTip.Substring(0, [Math]::Min(12, $state.RemoteTip.Length)))
            }
        }
        default {
            $remote = @($state.RemoteOnly | ForEach-Object { ([string]$_).Substring(0, [Math]::Min(12, ([string]$_).Length)) })
            return [pscustomobject]@{
                Ok = $false
                Message = ("git push {0} was rejected and the branch has diverged: origin/{0} carries commit(s) the local branch does not ({1}); refusing to force-push" -f $Branch, ($remote -join ', '))
            }
        }
    }
}

# True when the fetched PR head (origin/<branch>) does not contain origin/main.
# A failed fetch or a missing remote branch is "not behind": there is nothing
# to update, so it is never treated as an update attempt.
function Test-BranchBehindBase {
    param(
        [string]$Branch,
        [scriptblock]$Fetch = $null,
        [scriptblock]$ContainsProbe = $null
    )
    if (-not $Fetch) {
        $Fetch = {
            [pscustomobject]@{
                Output = @(& git -C $script:RepoRoot fetch --quiet origin 2>&1)
                Code   = $LASTEXITCODE
            }
        }
    }
    if (-not $ContainsProbe) {
        $ContainsProbe = {
            param([string]$BranchName)
            $head = [string](@(& git -C $script:RepoRoot rev-parse --verify --quiet "refs/remotes/origin/$BranchName" 2>$null) | Select-Object -First 1)
            $base = [string](@(& git -C $script:RepoRoot rev-parse --verify --quiet 'refs/remotes/origin/main' 2>$null) | Select-Object -First 1)
            if (-not $head -or -not $base) { return $false }
            & git -C $script:RepoRoot merge-base --is-ancestor 'origin/main' "origin/$BranchName" 2>$null
            return ($LASTEXITCODE -eq 1)
        }
    }
    $fetched = & $Fetch
    if ($null -eq $fetched -or [int]$fetched.Code -ne 0) { return $false }
    return [bool](& $ContainsProbe $Branch)
}

# A check failure on a branch that does not contain origin/main is a stale
# base, not a branch failure: GitHub does not re-run a PR's merge-ref checks
# when main moves. Update the branch once per delivery; an up-to-date branch,
# or a second failure after an update, is a genuine failure with no update.
function Get-StaleBaseRefreshDecision {
    param(
        [bool]$Behind,
        [int]$AttemptsUsed,
        [int]$Limit = 1
    )
    if (-not $Behind) {
        return [pscustomobject]@{ Action = 'fail'; Update = $false; Reason = 'the branch contains origin/main' }
    }
    if ($AttemptsUsed -ge $Limit) {
        return [pscustomobject]@{ Action = 'fail'; Update = $false; Reason = 'the stale-base update was already attempted for this delivery' }
    }
    [pscustomobject]@{ Action = 'update'; Update = $true; Reason = '' }
}

# Run one stale-base refresh: update the PR branch server-side, then
# fast-forward the lane worktree so the local tip matches the new remote head.
# Both probes are injected so a failure is deterministic in the self-tests.
function Invoke-StaleBaseRefresh {
    param(
        [string]$PrNumber,
        [string]$Branch,
        [scriptblock]$UpdateProbe = $null,
        [scriptblock]$FastForward = $null
    )
    if (-not $UpdateProbe) {
        $UpdateProbe = {
            [pscustomobject]@{
                Output = @(gh pr update-branch $PrNumber 2>&1)
                Code   = $LASTEXITCODE
            }
        }
    }
    if (-not $FastForward) {
        $FastForward = {
            [pscustomobject]@{
                Output = @(& git -C $script:RepoRoot pull --ff-only origin $Branch 2>&1)
                Code   = $LASTEXITCODE
            }
        }
    }
    $update = & $UpdateProbe
    if ($null -eq $update -or [int]$update.Code -ne 0) {
        $text = if ($update) { ((@($update.Output) | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ' } else { '' }
        return [pscustomobject]@{ Ok = $false; Message = ('gh pr update-branch {0} failed: {1}' -f $PrNumber, $text) }
    }
    $pull = & $FastForward
    if ($null -eq $pull -or [int]$pull.Code -ne 0) {
        $text = if ($pull) { ((@($pull.Output) | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ' } else { '' }
        return [pscustomobject]@{ Ok = $false; Message = ('the lane worktree could not fast-forward to origin/{0}: {1}' -f $Branch, $text) }
    }
    [pscustomobject]@{
        Ok      = $true
        Message = ''
        Detail  = ('PR #{0} was behind origin/main: updated the branch and fast-forwarded the lane' -f $PrNumber)
    }
}

# The architect follows up after PR submission: it spawns task-pr-watcher and
# returns a verdict the runner applies. A missing or unparseable verdict is not
# fatal; the runner falls back to its mechanical check wait.
function Invoke-ArchitectPrFollowUp([string]$TaskId, [string]$PrNumber) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) {
        return [pscustomobject]@{ Action = 'blocked'; Reason = 'task missing'; Evidence = '' }
    }
    # The watcher poll budget is a few minutes; cap the follow-up well below the
    # stage timeout so a stalled architect does not hold the lane.
    $timeout = [Math]::Min((Get-StageTimeout $queue), 10)
    $brief = Build-ArchitectPrFollowUpBrief $task $PrNumber
    $denied = @(Get-PrFollowUpDeniedTools)
    $result = Invoke-Claude $brief $timeout $TaskId 0 'acceptEdits' $denied 'task-architect' 'pr-followup'
    Write-ProcessOutput $result
    Write-Tail $result.Stdout
    if ($result.TimedOut) {
        return [pscustomobject]@{ Action = 'pending'; Reason = $result.Reason; Evidence = '' }
    }
    $verdict = ConvertFrom-PrFollowUpVerdict $result.Stdout
    if (-not $verdict) {
        $detail = 'PR #{0} architect follow-up returned no parseable verdict; continuing the mechanical check wait' -f $PrNumber
        Add-DeliveryProgress $TaskId 'pr-followup' $detail
        Write-RunnerLog ('    ' + $detail)
        return [pscustomobject]@{ Action = 'pending'; Reason = 'no parseable verdict'; Evidence = '' }
    }
    $suffix = if ($verdict.Reason) { ' - ' + $verdict.Reason } else { '' }
    Add-DeliveryProgress $TaskId 'pr-followup' ('PR #{0} architect follow-up: {1}{2}' -f $PrNumber, $verdict.Action, $suffix)
    Write-RunnerLog ('    PR #{0}: architect follow-up {1}{2}' -f $PrNumber, $verdict.Action, $suffix)
    [pscustomobject]@{
        Action      = $verdict.Action
        Reason      = $verdict.Reason
        Evidence    = $verdict.Evidence
        Substantive = $verdict.Substantive
    }
}

function Wait-ForChecks([string]$PrNumber, [string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    $branch = if ($task) { [string]$task.branch } else { '' }
    $n = Get-CheckWaitMinutes $queue
    $script:ConflictRepairsUsed = 0
    $script:ConflictRepairRaceRetriesUsed = 0
    $script:ConflictRepairMainTip = ''
    $script:CodeQlDismissalsUsed = $false

    $probe = {
        $lines = @(gh pr checks $PrNumber 2>&1)
        [pscustomobject]@{ Output = $lines; Code = $LASTEXITCODE }
    }
    $sleep = { param($Seconds) Start-Sleep -Milliseconds ([int][Math]::Ceiling(1000 * [double]$Seconds)) }
    $utcNow = { [DateTime]::UtcNow }
    $mergeableProbe = { Test-PrConflicting $PrNumber $branch }

    $ghCommand = Get-Command gh -ErrorAction SilentlyContinue
    if (-not $ghCommand) { throw 'gh was not found on PATH.' }

    while ($true) {
        $registration = Wait-ForCheckRegistration -PrNumber $PrNumber -WaitMinutes $n `
            -Probe $probe -Sleep $sleep -UtcNow $utcNow -MergeableProbe $mergeableProbe
        if ($registration -and $registration.PSObject.Properties['Conflict'] -and $registration.Conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if (Test-ConflictRepairFailure $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }
        if ($null -eq $registration) {
            throw "CI checks did not register for PR #$PrNumber within $n minute(s)"
        }

        $completionDeadline = ([DateTime]::UtcNow).AddMinutes($n)
        $watch = Start-Process -FilePath $ghCommand.Source `
            -ArgumentList @('pr', 'checks', $PrNumber, '--watch', '--interval', '10') `
            -NoNewWindow -PassThru
        $conflict = $false
        while (-not $watch.HasExited) {
            $remainingMs = ($completionDeadline - [DateTime]::UtcNow).TotalMilliseconds
            if ($remainingMs -le 0) { break }
            $sliceMs = [int][Math]::Min(10000, $remainingMs)
            if ($watch.WaitForExit($sliceMs)) { break }
            if (Test-PrConflicting $PrNumber $branch) { $conflict = $true; break }
        }
        $watchExited = $watch.HasExited
        if (-not $watchExited) {
            try { $watch.Kill() } catch { }
            $watch.WaitForExit()
            Write-RunnerLog ('    PR #{0}: gh pr checks --watch did not finish within {1} minute(s); checking the rollup' -f $PrNumber, $n)
        }
        $watchCode = if ($watchExited) { $watch.ExitCode } else { $null }

        if ($conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if (Test-ConflictRepairFailure $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }

        if ($watchExited -and $watchCode -ne 0) {
            Write-RunnerLog ('    PR #{0}: gh pr checks --watch exited {1}' -f $PrNumber, $watchCode)
        }

        # The rollup is the final verdict. A check still IN_PROGRESS or QUEUED
        # when the watch budget expires is pending, not failed: keep polling
        # until the hard cap of one more check_wait_minutes.
        $hardDeadline = ([DateTime]::UtcNow).AddMinutes($n)
        while ($true) {
            if (Test-PrConflicting $PrNumber $branch) { $conflict = $true; break }
            $json = gh pr view $PrNumber --json statusCheckRollup 2>$null
            $viewCode = $LASTEXITCODE
            if ($viewCode -ne 0 -or -not $json) {
                $failure = ('could not read the check rollup (gh pr view exit {0})' -f $viewCode)
                Write-RunnerLog ('    PR #{0}: {1}' -f $PrNumber, $failure)
                Add-ChecksFailedProgress $TaskId $PrNumber $branch @($failure) 'unknown' ('PR #{0} checks failed: {1}' -f $PrNumber, $failure)
                return $false
            }
            $rollup = ($json | ConvertFrom-Json).statusCheckRollup
            $verdict = Get-CheckVerdict $rollup
            if ($verdict.Failures.Count -gt 0) {
                $names = ($verdict.Failures -join ', ')
                $codeQl = Get-CodeQlOnlyFailure $rollup
                if ($null -ne $codeQl -and -not $script:CodeQlDismissalsUsed) {
                    $script:CodeQlDismissalsUsed = $true
                    if (Invoke-CodeQlAlertDismissal -PrNumber $PrNumber -TaskId $TaskId) {
                        if (Wait-ForCodeQlCheckRestart -PrNumber $PrNumber -WaitMinutes ([Math]::Max(1, [Math]::Min(5, [int]$n)))) {
                            break
                        }
                        Add-DeliveryProgress $TaskId 'triage' ('PR #{0} CodeQL check stayed failed after the analysis restart' -f $PrNumber)
                    }
                }
                # A failure on a branch that does not contain origin/main is a
                # stale base, not a branch failure. Update the branch once,
                # fast-forward the lane, and wait for the fresh merge-ref run.
                $behind = Test-BranchBehindBase $branch
                $decision = Get-StaleBaseRefreshDecision -Behind $behind -AttemptsUsed ([int]$script:StaleBaseRefreshesUsed)
                if ($decision.Update) {
                    $script:StaleBaseRefreshesUsed = [int]$script:StaleBaseRefreshesUsed + 1
                    $refresh = Invoke-StaleBaseRefresh -PrNumber $PrNumber -Branch $branch
                    if (-not $refresh.Ok) {
                        Write-RunnerLog ('    PR #{0}: checks failed - {1}; stale-base update failed: {2}' -f $PrNumber, $names, $refresh.Message)
                        Add-ChecksFailedProgress $TaskId $PrNumber $branch @($verdict.Failures) 'stale-base' ('PR #{0} checks failed: {1}; stale-base update failed: {2}' -f $PrNumber, $names, $refresh.Message)
                        return $false
                    }
                    Write-RunnerLog ('    PR #{0}: {1}' -f $PrNumber, $refresh.Detail)
                    Add-DeliveryProgress $TaskId 'branch-updated' $refresh.Detail
                    break
                }
                Write-RunnerLog ('    PR #{0}: checks failed - {1}' -f $PrNumber, $names)
                Add-ChecksFailedProgress $TaskId $PrNumber $branch @($verdict.Failures) 'deterministic' ('PR #{0} checks failed: {1}' -f $PrNumber, $names)
                return $false
            }
            if ($verdict.Ok) {
                Add-DeliveryProgress $TaskId 'checks-passed' ('PR #{0} checks passed' -f $PrNumber)
                return $true
            }
            $remaining = ($hardDeadline - [DateTime]::UtcNow).TotalSeconds
            if ($remaining -le 0) {
                $names = (@($verdict.Pending) -join ', ')
                Write-RunnerLog ('    PR #{0}: checks still pending at the hard cap - {1}' -f $PrNumber, $names)
                Add-ChecksFailedProgress $TaskId $PrNumber $branch @($verdict.Pending) 'check-wait' ('PR #{0} checks still pending after {1} extra minute(s): {2}' -f $PrNumber, $n, $names)
                return $false
            }
            Start-Sleep -Seconds ([int][Math]::Min(10, [Math]::Max(1, $remaining)))
        }
        if ($conflict) {
            $reason = Invoke-ConflictRepairCycle $TaskId $PrNumber
            if (Test-ConflictRepairFailure $reason) { throw "merge conflict repair failed for PR #${PrNumber}: $reason" }
            continue
        }
    }
}

# True when the task is claimed and checked in at 'implemented' with no PR yet.
# Delivery overlap submits the PR here so checks run during review, but the
# stage is deliberately left alone: only 'reviewed' may deliver.
function Test-EarlyPrSubmit($Task, [bool]$AlreadySubmitted) {
    if ($AlreadySubmitted) { return $false }
    if ($null -eq $Task) { return $false }
    if ([string]$Task.status -ne 'claimed') { return $false }
    if ([string]$Task.stage -ne 'implemented') { return $false }
    $pr = if ($Task.PSObject.Properties['pr']) { [string]$Task.pr } else { '' }
    if ($pr) { return $false }
    $branch = if ($Task.PSObject.Properties['branch']) { [string]$Task.branch } else { '' }
    if (-not $branch) { return $false }
    return $true
}

function Get-EarlyPrSubmitAction($Result) {
    if ($null -eq $Result) { return 'none' }
    if (-not $Result.PSObject.Properties['Submitted'] -or -not $Result.Submitted) { return 'none' }
    if (-not $Result.PSObject.Properties['Conflict'] -or -not $Result.Conflict) { return 'none' }
    $paths = @()
    if ($Result.PSObject.Properties['Paths'] -and $Result.Paths) { $paths = @($Result.Paths) }
    if ($paths.Count -eq 0) { return 'none' }
    'abort'
}

function Get-EarlyPrConflictProbe([scriptblock]$Probe) {
    $paths = @()
    try {
        $paths = @(& $Probe | Where-Object { $_ })
    } catch {
        return [pscustomobject]@{ Conflict = $false; Paths = @(); Error = $_.Exception.Message }
    }
    [pscustomobject]@{ Conflict = ($paths.Count -gt 0); Paths = @($paths); Error = '' }
}

function Invoke-EarlyPrConflictRepair {
    param(
        [string]$TaskId,
        [string]$PrNumber,
        [string]$Branch,
        [scriptblock]$ConflictProbe = $null,
        [scriptblock]$RepairAction = $null
    )
    $script:ConflictRepairsUsed = 0
    $script:ConflictRepairRaceRetriesUsed = 0
    $script:ConflictRepairMainTip = ''
    if (-not $ConflictProbe) {
        $ConflictProbe = { Get-ConflictingPaths $Branch }
    }
    if (-not $RepairAction) {
        $RepairAction = { Invoke-ConflictRepairCycle $TaskId $PrNumber }
    }
    $paths = @(& $ConflictProbe | Where-Object { $_ })
    if ($paths.Count -eq 0) {
        return [pscustomobject]@{ Conflict = $false; Paths = @(); Repaired = $false; Reason = '' }
    }
    $reason = & $RepairAction
    $reasonText = if ($null -eq $reason) { '' } else { [string]$reason }
    [pscustomobject]@{
        Conflict = $true
        Paths    = @($paths)
        Repaired = ($reasonText -eq '')
        Reason   = $reasonText
    }
}

function Get-EarlyPrRepairDecision($Repair) {
    if ($null -eq $Repair) { return 'fail' }
    $repaired = ($Repair.PSObject.Properties['Repaired'] -and [bool]$Repair.Repaired)
    $conflict = ($Repair.PSObject.Properties['Conflict'] -and [bool]$Repair.Conflict)
    $reason = if ($Repair.PSObject.Properties['Reason'] -and $null -ne $Repair.Reason) { [string]$Repair.Reason } else { '' }
    if ($repaired -or -not $conflict -or $reason -eq 'conflict-unverified') { return 'restart' }
    'fail'
}

function Test-ConflictRepairFailure($Reason) {
    if ($null -eq $Reason) { return $false }
    $text = [string]$Reason
    if (-not $text) { return $false }
    if ($text -eq 'conflict-unverified') { return $false }
    return $true
}

# Push the task branch and open (or find) its PR without advancing the stage.
# Any failure is logged and returns Submitted false so the poll retries; delivery
# repeats the push and PR lookup, so a miss only costs the overlap. After the
# PR is recorded, probe for a merge conflict immediately with the local
# merge-tree so the architect can be stopped before review finishes.
function Invoke-EarlyPrSubmit([string]$TaskId) {
    $task = $null
    try {
        $task = Find-Task (Read-Queue) $TaskId
    } catch {
        Write-RunnerLog ("    early pr submit skipped for {0}: {1}" -f $TaskId, $_.Exception.Message)
        return [pscustomobject]@{ Submitted = $false; PrNumber = ''; Conflict = $false; Paths = @() }
    }
    if (-not (Test-EarlyPrSubmit $task $false)) { return [pscustomobject]@{ Submitted = $false; PrNumber = ''; Conflict = $false; Paths = @() } }

    $branch = [string]$task.branch
    $pushed = $false
    try {
        Push-Location $script:RepoRoot
        $pushed = $true
        $currentBranch = ([string](git rev-parse --abbrev-ref HEAD)).Trim()
        if ($LASTEXITCODE -ne 0) { throw 'git rev-parse --abbrev-ref HEAD failed' }
        if ($currentBranch -ne $branch) {
            Write-RunnerLog ("    early pr submit deferred: worktree is on '{0}', not '{1}'" -f $currentBranch, $branch)
            return [pscustomobject]@{ Submitted = $false; PrNumber = ''; Conflict = $false; Paths = @() }
        }

        git push --quiet -u origin $branch
        if ($LASTEXITCODE -ne 0) { throw "git push $branch failed" }

        $prNumber = ([string](gh pr list --head $branch --state open --json number --jq '.[0].number' 2>$null)).Trim()
        $prUrl = ''
        $opened = $false
        if (-not $prNumber) {
            $body = @"
$($task.goal)

Generated by the task queue.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
"@
            $prUrl = ([string](gh pr create --base main --head $branch --title ([string]$task.title) --body $body)).Trim()
            if ($LASTEXITCODE -ne 0 -or -not $prUrl) { throw 'gh pr create failed' }
            $prNumber = ($prUrl -replace '^.*/', '').Trim()
            $opened = $true
        } else {
            $prUrl = ([string](gh pr view $prNumber --json url --jq '.url' 2>$null)).Trim()
        }
        if (-not $prUrl) {
            $prUrl = "https://github.com/flex-connect/flex-odbc/pull/$prNumber"
        }

        $detail = 'PR #{0} submitted at stage implemented; checks run during review' -f $prNumber
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current -and [string]$current.stage -eq 'implemented' -and -not [string]$current.pr) {
                $current.pr = $prUrl
                Add-TaskProgressEvent $current 'pr-submitted' $detail
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        if ($opened) { Write-RunnerLog ('    PR #{0} opened early' -f $prNumber) }
        Write-RunnerLog $detail 'architect' 'pr'
        $probe = Get-EarlyPrConflictProbe { Get-ConflictingPaths $branch }
        if ($probe.Error) {
            Write-RunnerLog ('    PR #{0} early conflict probe failed: {1}' -f $prNumber, $probe.Error)
        }
        if ($probe.Conflict) {
            Write-RunnerLog ('    PR #{0} early conflict with origin/main in: {1}' -f $prNumber, (@($probe.Paths) -join ', '))
        }
        return [pscustomobject]@{ Submitted = $true; PrNumber = $prNumber; Conflict = [bool]$probe.Conflict; Paths = @($probe.Paths) }
    } catch {
        Write-RunnerLog ("    early pr submit failed for {0}: {1}" -f $TaskId, $_.Exception.Message)
        return [pscustomobject]@{ Submitted = $false; PrNumber = ''; Conflict = $false; Paths = @() }
    } finally {
        if ($pushed) { Pop-Location }
    }
}

# Frozen paths protected by the fixture-freeze guard (check-fixture-freeze.ps1).
function Get-FixtureFrozenPrefixes {
    @(
        'test-data/expected/',
        'docs/test-specs/',
        'tools/sqlserver-baseline/Scenarios/'
    )
}

# $true when the task's declared touches overlap a frozen path, or when touches
# are missing, empty, or non-normalized (fail closed: an unknown touch set may
# include one).
function Test-TaskTouchesFrozenPath($Task) {
    $touches = @(Get-TaskTouches $Task)
    if ($touches.Count -eq 0) { return $true }
    foreach ($touch in $touches) {
        $raw = ([string]$touch).Trim() -replace '\\', '/'
        $segments = @($raw -split '/' | Where-Object { $_ -and $_ -ne '.' })
        # A parent segment can escape the declared prefix; fail closed.
        if (@($segments | Where-Object { $_ -eq '..' }).Count -gt 0) { return $true }
        $normalized = $segments -join '/'
        if (-not $normalized) { return $true }
        foreach ($prefix in (Get-FixtureFrozenPrefixes)) {
            if (Test-PathPrefixOverlap $normalized $prefix) { return $true }
        }
    }
    $false
}

function Test-FixtureFreezeForTask($Task, [string]$RepoRoot = $script:RepoRoot) {
    # A tooling fix task skips the tester and fixture stages, so it has no
    # fixture commit to freeze. Its diff is restricted to scripts/ and docs/
    # by the delivery guard, so there is no frozen path to protect.
    if ($Task -and $Task.PSObject.Properties['tooling_fix_for'] -and $Task.tooling_fix_for) {
        return [pscustomobject]@{ Ok = $true; Skipped = $true; Reason = 'tooling fix task has no fixture commit' }
    }
    $entry = $null
    if ($Task -and $Task.PSObject.Properties['progress'] -and $Task.progress) {
        $entries = @($Task.progress)
        for ($i = $entries.Count - 1; $i -ge 0; $i--) {
            $candidate = $entries[$i]
            if ($null -eq $candidate) { continue }
            $eventName = [string]$candidate.event
            if ($eventName -eq 'fixture-committed' -or $eventName -eq 'fixture_committed') {
                $entry = $candidate
                break
            }
        }
    }
    $commit = ''
    if ($entry -and $entry.PSObject.Properties['commit']) { $commit = ([string]$entry.commit).Trim() }
    if ([string]::IsNullOrWhiteSpace($commit)) {
        # A task whose declared touches overlap no frozen path (for example an
        # ADR task touching only docs/adr/) has no fixture commit to freeze:
        # the guard protects only test-data/expected/, docs/test-specs/, and
        # tools/sqlserver-baseline/Scenarios/. Missing or empty touches fail
        # closed. A recorded fixture commit always runs the freeze check.
        if (-not (Test-TaskTouchesFrozenPath $Task)) {
            return [pscustomobject]@{ Ok = $true; Skipped = $true; Reason = 'task touches no frozen path' }
        }
        return [pscustomobject]@{ Ok = $false; Reason = 'no recorded fixture commit (fixture-committed event has no commit)' }
    }
    $branch = ''
    if ($Task -and $Task.PSObject.Properties['branch']) { $branch = ([string]$Task.branch).Trim() }
    $head = Get-TaskBranchTip $branch $RepoRoot
    if ([string]::IsNullOrWhiteSpace($head)) {
        return [pscustomobject]@{ Ok = $false; Reason = ("cannot resolve task branch '{0}'" -f $branch) }
    }
    $scriptPath = Join-Path $script:ScriptRoot 'check-fixture-freeze.ps1'
    try {
        $output = @(& $scriptPath -FixtureCommit $commit -Head $head -RepoRoot $RepoRoot 2>&1)
        $code = $LASTEXITCODE
    } catch {
        return [pscustomobject]@{ Ok = $false; Reason = (Remove-CredentialText $_.Exception.Message) }
    }
    if ($code -eq 0) { return [pscustomobject]@{ Ok = $true; Reason = '' } }
    # The remap notice is informational; the violation line follows it.
    $first = @($output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ -and $_ -notmatch '^fixture freeze: remapped fixture commit ' }) | Select-Object -First 1
    if ([string]::IsNullOrWhiteSpace($first)) { $first = "check-fixture-freeze.ps1 exited $code" }
    return [pscustomobject]@{ Ok = $false; Reason = $first }
}

function Test-ReviewerWorkingTreeUnchanged([string]$RepoRoot, [string]$BranchTip, [string]$RecordedStatus) {
    $current = Get-RepoHeadAndStatus $RepoRoot
    if ($null -eq $current) {
        return [pscustomobject]@{ Ok = $false; Reason = 'cannot read git state' }
    }
    # The status snapshot belongs to the task branch. When the lane worktree
    # is on another branch, the tip check is the meaningful one; the
    # post-checkout guard inside Invoke-Delivery verifies the status.
    if ($current.Tip -eq $BranchTip -and $current.Status -ne $RecordedStatus) {
        return [pscustomobject]@{ Ok = $false; Reason = 'working tree changed during review' }
    }
    return [pscustomobject]@{ Ok = $true; Reason = '' }
}

function Test-ReviewerTreeUnchanged($Task, [string]$RepoRoot = $script:RepoRoot) {
    $entry = $null
    $entryIndex = -1
    if ($Task -and $Task.PSObject.Properties['progress'] -and $Task.progress) {
        $entries = @($Task.progress)
        for ($i = $entries.Count - 1; $i -ge 0; $i--) {
            $candidate = $entries[$i]
            if ($null -eq $candidate) { continue }
            if ([string]$candidate.event -eq 'reviewer-start') { $entry = $candidate; $entryIndex = $i; break }
        }
    }
    if ($null -eq $entry) {
        return [pscustomobject]@{ Ok = $true; Skipped = $true; Reason = 'no reviewer-start' }
    }
    $hasTip = $entry.PSObject.Properties['tip'] -and $null -ne $entry.tip -and -not [string]::IsNullOrWhiteSpace([string]$entry.tip)
    $hasStatus = $entry.PSObject.Properties['status'] -and $null -ne $entry.status
    if (-not $hasTip -or -not $hasStatus) {
        return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = 'reviewer-start has no recorded tip/status' }
    }
    $recordedTip = ([string]$entry.tip).Trim()
    $recordedStatus = (([string]$entry.status) -replace "`r`n", "`n").TrimEnd("`n")
    $branch = ''
    if ($Task -and $Task.PSObject.Properties['branch']) { $branch = ([string]$Task.branch).Trim() }
    $branchTip = Get-TaskBranchTip $branch $RepoRoot
    if ([string]::IsNullOrWhiteSpace($branchTip)) {
        return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = ("cannot resolve task branch '{0}'" -f $branch) }
    }
    # A runner-recorded triage fix, review fix, or PR-link commit after the
    # last reviewer-start advances the branch tip past the reviewed snapshot.
    # Accept it when the branch tip is that commit and the reviewed snapshot is
    # still in its history; a legacy review-fix-done without a commit accepts
    # only an immediate child of the reviewer-start snapshot.
    if ($Task -and $Task.PSObject.Properties['progress'] -and $Task.progress) {
        $entries = @($Task.progress)
        for ($i = $entries.Count - 1; $i -gt $entryIndex; $i--) {
            $candidate = $entries[$i]
            if ($null -eq $candidate) { continue }
            $eventName = [string]$candidate.event
            if ($eventName -eq 'pr-link') {
                $linkCommit = ''
                if ($candidate.PSObject.Properties['commit']) { $linkCommit = ([string]$candidate.commit).Trim() }
                if ($linkCommit -and $branchTip -eq $linkCommit -and $linkCommit -ne $recordedTip) {
                    & git -C $RepoRoot merge-base --is-ancestor $recordedTip $linkCommit 2>$null
                    if ($LASTEXITCODE -eq 0) {
                        $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                        if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                        return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                    }
                }
                # A later fix or catch-up merge may sit on top of the link
                # commit; keep scanning for it.
                continue
            }
            if ($eventName -eq 'triage-fix') {
                $fixCommit = ''
                if ($candidate.PSObject.Properties['commit']) { $fixCommit = ([string]$candidate.commit).Trim() }
                if ($fixCommit -and $branchTip -eq $fixCommit) {
                    # A commit equal to the recorded tip is its own ancestor;
                    # it does not advance the tip, so fall through to the
                    # working-tree status check instead of accepting early.
                    if ($fixCommit -ne $recordedTip) {
                        & git -C $RepoRoot merge-base --is-ancestor $recordedTip $fixCommit 2>$null
                        if ($LASTEXITCODE -eq 0) {
                            $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                            if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                            return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                        }
                    }
                }
                break
            }
            if ($eventName -eq 'review-fix-done' -or $eventName -eq 'operator-fixed') {
                $fixCommit = ''
                if ($candidate.PSObject.Properties['commit']) { $fixCommit = ([string]$candidate.commit).Trim() }
                if ($fixCommit) {
                    if ($branchTip -eq $fixCommit -and $fixCommit -ne $recordedTip) {
                        & git -C $RepoRoot merge-base --is-ancestor $recordedTip $fixCommit 2>$null
                        if ($LASTEXITCODE -eq 0) {
                            $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                            if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                            return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                        }
                    }
                    break
                }
                if ($branchTip -ne $recordedTip) {
                    & git -C $RepoRoot merge-base --is-ancestor $recordedTip $branchTip 2>$null
                    if ($LASTEXITCODE -eq 0) {
                        if ((Test-IsRunnerMainCatchUpMerge $Task $recordedTip $branchTip $RepoRoot) -or (Test-IsRunnerRemoteTipFastForward $Task $recordedTip $branchTip $RepoRoot)) {
                            $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                            if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                            return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                        }
                        $tipParentsRaw = ([string](@(& git -C $RepoRoot rev-list --parents -n 1 $branchTip 2>$null) | Select-Object -First 1) ?? '').Trim()
                        $tipParentFields = @($tipParentsRaw -split '\s+' | Where-Object { $_ })
                        if ($tipParentFields.Count -eq 2 -and $tipParentFields[1] -eq $recordedTip) {
                            $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                            if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                            return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                        }
                        if ($tipParentFields.Count -eq 3 -and (Test-MergeSecondParentIsOriginMain $branchTip $RepoRoot)) {
                            $firstParent = $tipParentFields[1]
                            $firstParentsRaw = ([string](@(& git -C $RepoRoot rev-list --parents -n 1 $firstParent 2>$null) | Select-Object -First 1) ?? '').Trim()
                            $firstParentFields = @($firstParentsRaw -split '\s+' | Where-Object { $_ })
                            if ($firstParentFields.Count -eq 2 -and $firstParentFields[1] -eq $recordedTip) {
                                $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
                                if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
                                return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
                            }
                        }
                    }
                }
                break
            }
        }
    }
    if ($branchTip -ne $recordedTip -and ((Test-IsRunnerMainCatchUpMerge $Task $recordedTip $branchTip $RepoRoot) -or (Test-IsRunnerRemoteTipFastForward $Task $recordedTip $branchTip $RepoRoot))) {
        $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
        if (-not $statusCheck.Ok) { return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason } }
        return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
    }
    if ($branchTip -ne $recordedTip) {
        return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = ("tip {0} -> {1}" -f $recordedTip, $branchTip) }
    }
    $statusCheck = Test-ReviewerWorkingTreeUnchanged $RepoRoot $branchTip $recordedStatus
    if (-not $statusCheck.Ok) {
        return [pscustomobject]@{ Ok = $false; Skipped = $false; Reason = $statusCheck.Reason }
    }
    return [pscustomobject]@{ Ok = $true; Skipped = $false; Reason = '' }
}

function Set-TaskGuardBlock([string]$TaskId, [string]$Message, [string]$Event) {
    $lock = Enter-QueueLock
    try {
        $queue = Read-Queue
        $current = Find-Task $queue $TaskId
        if ($current) {
            $current.status = 'blocked'
            $current | Add-Member -NotePropertyName last_error -NotePropertyValue $Message -Force
            $current | Add-Member -NotePropertyName claimed_at -NotePropertyValue $null -Force
            $current | Add-Member -NotePropertyName claimed_by_pid -NotePropertyValue $null -Force
            Add-TaskProgressEvent $current $Event $Message
            Save-Queue $queue
        }
    } finally {
        $lock.Dispose()
    }
}

function Test-DeliveryGuard([string]$TaskId, [string]$RepoRoot = $script:RepoRoot) {
    [void](Sync-ReplayedTaskProgress $TaskId)
    $task = Find-Task (Read-Queue) $TaskId
    if (-not $task) { return [pscustomobject]@{ Ok = $false; Message = 'task missing' } }
    $freeze = Test-FixtureFreezeForTask $task $RepoRoot
    if (-not $freeze.Ok) {
        # check-fixture-freeze.ps1 already prefixes its output with
        # 'fixture freeze: '; add the prefix only when the reason lacks it so
        # the blocked message carries a single prefix.
        $reason = [string]$freeze.Reason
        $message = if ($reason.StartsWith('fixture freeze:')) { $reason } else { 'fixture freeze: ' + $reason }
        Set-TaskGuardBlock $TaskId $message 'fixture-freeze-blocked'
        return [pscustomobject]@{ Ok = $false; Message = $message }
    }
    $review = Test-ReviewerTreeUnchanged $task $RepoRoot
    if (-not $review.Ok) {
        $message = 'reviewer tree changed during review: ' + $review.Reason
        Set-TaskGuardBlock $TaskId $message 'reviewer-tree-violation'
        return [pscustomobject]@{ Ok = $false; Message = $message }
    }
    return [pscustomobject]@{ Ok = $true; Message = '' }
}

# Record the PR link in the tracking items this task closes. The architect
# closes the items before the PR exists, so the closure commit cannot carry
# the PR number; the runner adds `- PR: #NNNN` (and `PR #NNNN` in status_text)
# once the PR is open, regenerates the views, and commits the docs-only change
# on the task branch. The link is metadata: a failed update or tracking check
# restores the files and returns Committed false so delivery continues.
function Update-TrackingPrLink {
    param(
        [string]$TaskId,
        [string]$PrNumber,
        [string]$RepoRoot = $script:RepoRoot,
        [string]$Today = ''
    )
    $result = [pscustomobject]@{ Committed = $false; Commit = ''; Detail = ''; Items = @() }
    if (-not $TaskId -or -not $PrNumber -or $PrNumber -notmatch '^\d+$') { return $result }
    $task = $null
    try { $task = Find-Task (Read-Queue) $TaskId } catch { }
    if (-not $task) { return $result }
    $ids = [System.Collections.Generic.List[string]]::new()
    $ids.Add($TaskId)
    if ($task.PSObject.Properties['closes'] -and $task.closes) {
        foreach ($closeId in @($task.closes)) {
            $text = ([string]$closeId).Trim()
            if ($text -and -not $ids.Contains($text)) { $ids.Add($text) }
        }
    }
    $itemsRoot = Join-Path $RepoRoot 'docs\tracking\items'
    if (-not (Test-Path -LiteralPath $itemsRoot)) { return $result }
    $itemFiles = @{}
    foreach ($file in @(Get-ChildItem -LiteralPath $itemsRoot -Recurse -Filter '*.md' -File)) {
        $itemFiles[$file.BaseName] = $file.FullName
    }
    if (-not $Today) { $Today = [DateTime]::UtcNow.ToString('yyyy-MM-dd') }
    $utf8 = [System.Text.UTF8Encoding]::new($false)
    $originals = @{}
    $changedItems = [System.Collections.Generic.List[string]]::new()
    foreach ($id in $ids) {
        if (-not $itemFiles.ContainsKey($id)) { continue }
        $path = $itemFiles[$id]
        $text = [System.IO.File]::ReadAllText($path)
        if ($text -notmatch '(?s)^---\n(.*?)\n---\n(.*)$') { continue }
        $fm = $Matches[1]
        $body = $Matches[2]
        $state = ''
        if ($fm -match '(?m)^state:\s*(\S+)\s*$') { $state = $Matches[1].Trim() }
        if ($state -notin @('resolved', 'wontfix')) { continue }
        $fmLines = $fm -split "`n"
        $fmChanged = $false
        for ($i = 0; $i -lt $fmLines.Count; $i++) {
            if ($fmLines[$i] -match '^status_text:\s*(.*)$') {
                $st = $Matches[1]
                if ($st -notmatch ('PR #' + $PrNumber + '\b')) {
                    $idx = $st.IndexOf(')')
                    if ($idx -ge 0) { $st = $st.Substring(0, $idx) + ', PR #' + $PrNumber + $st.Substring($idx) }
                    else { $st = $st + ' (PR #' + $PrNumber + ')' }
                    $fmLines[$i] = 'status_text: ' + $st
                    $fmChanged = $true
                }
            } elseif ($fmLines[$i] -match '^updated:') {
                if ($fmLines[$i] -ne ('updated: ' + $Today)) {
                    $fmLines[$i] = 'updated: ' + $Today
                    $fmChanged = $true
                }
            }
        }
        $newFm = if ($fmChanged) { $fmLines -join "`n" } else { $fm }
        $bodyLines = $body -split "`n"
        $hasPr = $false
        $hasTask = $false
        foreach ($line in $bodyLines) {
            if ($line -match '^- PR:') { $hasPr = $true }
            if ($line -match '^- Task:') { $hasTask = $true }
        }
        $insert = @()
        if ($id -ne $TaskId -and -not $hasTask) { $insert += ('- Task: ' + $TaskId) }
        if (-not $hasPr) { $insert += ('- PR: #' + $PrNumber) }
        $newBody = $body
        if ($insert.Count -gt 0) {
            $resIdx = -1
            for ($i = 0; $i -lt $bodyLines.Count; $i++) {
                if ($bodyLines[$i] -match '^- Resolved') { $resIdx = $i; break }
            }
            if ($resIdx -ge 0) {
                $newLines = @()
                if ($resIdx -gt 0) { $newLines += $bodyLines[0..($resIdx - 1)] }
                $newLines += $insert
                $newLines += $bodyLines[$resIdx..($bodyLines.Count - 1)]
                $newBody = $newLines -join "`n"
            } else {
                $newBody = $body.TrimEnd("`n") + "`n" + ($insert -join "`n") + "`n"
            }
        }
        $newText = "---`n" + $newFm + "`n---`n" + $newBody
        if ($newText -ne $text) {
            $originals[$path] = $text
            [System.IO.File]::WriteAllText($path, $newText, $utf8)
            $changedItems.Add($id)
        }
    }
    if ($changedItems.Count -eq 0) { return $result }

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
    function Restore-TrackingFiles {
        foreach ($p in $originals.Keys) { [System.IO.File]::WriteAllText($p, $originals[$p], $utf8) }
        foreach ($p in $viewOriginals.Keys) { [System.IO.File]::WriteAllText($p, $viewOriginals[$p], $utf8) }
        if (Test-Path -LiteralPath $archiveDir) {
            foreach ($f in @(Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
                if (-not $viewOriginals.ContainsKey($f.FullName)) { Remove-Item -LiteralPath $f.FullName -Force }
            }
        }
    }

    $updateScript = Join-Path $script:ScriptRoot 'update-tracking.ps1'
    $checkScript = Join-Path $script:ScriptRoot 'check-tracking.ps1'
    if (-not (Test-Path -LiteralPath $updateScript) -or -not (Test-Path -LiteralPath $checkScript)) {
        Restore-TrackingFiles
        $result.Detail = 'tracking scripts not found; PR link not recorded'
        return $result
    }
    $updateOut = @(& $updateScript -Root $RepoRoot *>&1)
    if ($LASTEXITCODE -ne 0) {
        Restore-TrackingFiles
        $result.Detail = 'update-tracking failed; PR link not recorded: ' + ((@($updateOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return $result
    }
    $checkOut = @(& $checkScript -Root $RepoRoot -SkipQueue *>&1)
    if ($LASTEXITCODE -ne 0) {
        Restore-TrackingFiles
        $result.Detail = 'check-tracking failed; PR link not recorded: ' + ((@($checkOut | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join ' ')
        return $result
    }

    $changedPaths = [System.Collections.Generic.List[string]]::new()
    foreach ($p in $originals.Keys) { $changedPaths.Add(([System.IO.Path]::GetRelativePath($RepoRoot, $p) -replace '\\', '/')) }
    foreach ($p in $viewOriginals.Keys) {
        if ([System.IO.File]::ReadAllText($p) -ne $viewOriginals[$p]) {
            $changedPaths.Add(([System.IO.Path]::GetRelativePath($RepoRoot, $p) -replace '\\', '/'))
        }
    }
    if (Test-Path -LiteralPath $archiveDir) {
        foreach ($f in @(Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
            if (-not $viewOriginals.ContainsKey($f.FullName)) {
                $changedPaths.Add(([System.IO.Path]::GetRelativePath($RepoRoot, $f.FullName) -replace '\\', '/'))
            }
        }
    }
    if ($changedPaths.Count -eq 0) { return $result }
    $pathArray = @($changedPaths | Select-Object -Unique)
    & git -C $RepoRoot add -- @pathArray 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        Restore-TrackingFiles
        $result.Detail = 'git add failed; PR link not recorded'
        return $result
    }
    & git -C $RepoRoot commit -q -m ("Record PR #{0} in tracking items" -f $PrNumber) -m ("Task: {0}" -f $TaskId) 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        & git -C $RepoRoot restore --staged -- @pathArray 2>$null | Out-Null
        Restore-TrackingFiles
        $result.Detail = 'git commit failed; PR link not recorded'
        return $result
    }
    $sha = ([string](@(& git -C $RepoRoot rev-parse HEAD 2>$null) | Select-Object -First 1)).Trim()
    $result.Committed = $true
    $result.Commit = $sha
    $result.Items = @($changedItems)
    $result.Detail = 'recorded PR #{0} in tracking item(s): {1}' -f $PrNumber, (@($changedItems) -join ', ')
    return $result
}

function Invoke-Delivery([string]$TaskId) {
    $queue = Read-Queue
    $task = Find-Task $queue $TaskId
    if (-not $task) { return [pscustomobject]@{ Ok = $false; Message = 'task missing' } }
    $branch = [string]$task.branch
    $branchError = Get-TaskBranchError $branch
    if ($branchError) {
        $message = $branchError
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.status = 'blocked'
                $current.last_error = $message
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        return [pscustomobject]@{ Ok = $false; Message = $message }
    }

    Push-Location $script:RepoRoot
    try {
        $prNumber = ''
        $changed = @()
        if ($task.pr) { $prNumber = ([string]$task.pr -replace '^.*/', '') }
        # A repair changes the branch tip; never reuse the previous failure
        # excerpt for the next delivery of the same PR.
        if ($prNumber -and $script:CiExcerptCache.ContainsKey("pr:$prNumber")) {
            $script:CiExcerptCache.Remove("pr:$prNumber")
        }
        $prState = ''
        if ($prNumber) {
            $prState = ([string](& gh pr view $prNumber --json state --jq '.state' 2>$null)).Trim()
        }
        $alreadyMerged = ($prState -eq 'MERGED')

        if ($prState -eq 'CLOSED') {
            $message = "PR #$prNumber was closed without merging"
            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $TaskId
                if ($current) {
                    $current.status = 'blocked'
                    $current.last_error = $message
                    $current.claimed_at = $null
                    $current.claimed_by_pid = $null
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            throw $message
        }

        if (-not $alreadyMerged) {
            $current = (git rev-parse --abbrev-ref HEAD).Trim()
            if ($current -ne $branch) {
                git checkout --quiet $branch
                if ($LASTEXITCODE -ne 0) {
                    $holders = (@(& git -C $script:RepoRoot worktree list) -join '; ')
                    throw "git checkout $branch failed in '$script:RepoRoot'; a branch can be checked out in only one worktree. Worktrees: $holders"
                }
            }

            $ff = Sync-LaneBranchFastForward $branch
            if (-not $ff.Ok) {
                Write-RunnerLog ('    task {0}: {1}' -f $TaskId, $ff.Message)
                throw $ff.Message
            }
            if ($ff.FastForwarded) {
                Write-RunnerLog ('    task {0}: fast-forwarded {1} to origin/{1}' -f $TaskId, $branch)
                Add-DeliveryProgress $TaskId 'branch-updated' ("fast-forwarded {0} to origin/{0}" -f $branch)
            }

            $catchUp = Merge-OriginMainIntoBranch $branch
            if ($catchUp.Ok -and $catchUp.Merged) {
                Write-RunnerLog ('    task {0}: {1}' -f $TaskId, $catchUp.Detail)
                Add-DeliveryProgress $TaskId 'branch-updated' ([string]$catchUp.Detail)
            } elseif ($catchUp.Conflict) {
                Write-RunnerLog ('    task {0}: {1}' -f $TaskId, $catchUp.Detail)
            } elseif (-not $catchUp.Ok) {
                throw ("origin/main catch-up failed: {0}" -f $catchUp.Detail)
            }

            $guard = Test-DeliveryGuard $TaskId
            if (-not $guard.Ok) {
                return [pscustomobject]@{ Ok = $false; Message = $guard.Message }
            }

            $push = Sync-DeliveryBranch $branch $TaskId
            if (-not $push.Ok) { throw $push.Message }
            if ($push.Detail) {
                if (Sync-TaskReplayProgress $TaskId) {
                    Write-RunnerLog ('    task {0}: re-recorded the replayed fixture/tip commits' -f $TaskId)
                }
            }

            if (-not $prNumber) {
                $existing = gh pr list --head $branch --state open --json number --jq '.[0].number' 2>$null
                if ($LASTEXITCODE -eq 0 -and $existing) { $prNumber = ([string]$existing).Trim() }
            }
            $opened = $false
            $prUrl = ''
            if (-not $prNumber) {
                $body = @"
$($task.goal)

Generated by the task queue.

🤖 Generated with [Claude Code](https://claude.com/claude-code)
"@
                $prUrl = ([string](gh pr create --base main --head $branch --title ([string]$task.title) --body $body)).Trim()
                if ($LASTEXITCODE -ne 0) { throw 'gh pr create failed' }
                $prNumber = ($prUrl -replace '^.*/', '').Trim()
                $opened = $true
            }

            $lock = Enter-QueueLock
            try {
                $queue = Read-Queue
                $current = Find-Task $queue $TaskId
                if ($current) {
                    if ($prUrl) { $current.pr = $prUrl }
                    $current.stage = 'pr_open'
                    Add-TaskProgressEvent $current 'pr-submitted' ('PR #{0} submitted' -f $prNumber)
                    Save-Queue $queue
                }
            } finally {
                $lock.Dispose()
            }
            if ($opened) { Write-RunnerLog ('    PR #{0} opened' -f $prNumber) }
            Write-RunnerLog ('PR #{0} submitted' -f $prNumber) 'architect' 'pr'

            # The architect closes the tracking items before the PR exists, so
            # the closure commit cannot carry the PR number. Record the link
            # now that the PR is open and push the docs-only commit so the
            # checks run on the final tip.
            $prLink = Update-TrackingPrLink $TaskId $prNumber
            if ($prLink.Committed) {
                Add-DeliveryProgress $TaskId 'pr-link' $prLink.Detail @{ commit = $prLink.Commit }
                $linkPush = Sync-DeliveryBranch $branch $TaskId
                if (-not $linkPush.Ok) { throw $linkPush.Message }
            } elseif ($prLink.Detail) {
                Write-RunnerLog ('    ' + $prLink.Detail)
            }

            # The runner executes delivery; the architect follows up. It reads
            # the PR through task-pr-watcher and tells the runner whether to
            # wait, merge, or stop. The mechanical wait below still re-verifies
            # every check before the merge.
            $followUp = Invoke-ArchitectPrFollowUp $TaskId $prNumber
            $stop = Get-PrFollowUpDeliveryStop $followUp.Action
            if ($stop) {
                throw ('PR follow-up {0} for PR #{1}: {2}' -f $stop, $prNumber, $followUp.Reason)
            }
            $followUpRepair = $followUp.Action -eq 'repair'
            if ($followUpRepair) {
                # The mechanical check wait below runs first: it dismisses a
                # CodeQL-only failure and refreshes a stale base. A surviving
                # failure then routes to the architect repair brief.
                $detail = 'PR follow-up requested repair for PR #{0}; running the mechanical check wait: {1}' -f $prNumber, $followUp.Reason
                Write-RunnerLog ('    ' + $detail)
                Add-DeliveryProgress $TaskId 'pr-followup' $detail
            }

            # One stale-base refresh per delivery, shared by both waits below.
            $script:StaleBaseRefreshesUsed = 0
            if (-not (Wait-ForChecks $prNumber $TaskId)) {
                # The follow-up judged the failure code-fixable. Route it through
                # the same architect repair transition as the triage verdict,
                # under a fresh queue lock, so the budget and the identical-
                # failure guard stay shared. A refusal still blocks the task.
                if ($followUpRepair) {
                    $route = $null
                    $lock = Enter-QueueLock
                    try {
                        $queue = Read-Queue
                        $current = Find-Task $queue $TaskId
                        if ($current) {
                            $route = Invoke-ArchitectRepairRoute $current $followUp
                            if ($route.Routed) { Save-Queue $queue }
                        }
                    } finally {
                        $lock.Dispose()
                    }
                    if ($route -and $route.Routed) {
                        $detail = 'PR follow-up requested repair for PR #{0}; routed to the architect repair brief: {1}' -f $prNumber, $route.Detail
                        Write-RunnerLog ('    ' + $detail)
                        return [pscustomobject]@{ Ok = $false; Requeued = $true; Message = $detail }
                    }
                    $refusal = if ($route) { [string]$route.Refusal } else { 'task missing' }
                    throw ('PR follow-up requested repair for PR #{0}; repair refused: {1}' -f $prNumber, $refusal)
                }
                throw "checks failed for PR #$prNumber"
            }

            $missing = @(Get-MissingRequiredChecks $prNumber)
            if ($missing.Count -gt 0) {
                $detail = 'PR #{0} is missing required check contexts ({1}); updating the branch' -f $prNumber, ($missing -join ', ')
                Write-RunnerLog ('    ' + $detail)
                Add-DeliveryProgress $TaskId 'branch-updated' $detail
                $update = @(gh pr update-branch $prNumber 2>&1)
                if ($LASTEXITCODE -ne 0) {
                    Write-RunnerLog ('    PR #{0}: gh pr update-branch exited {1}: {2}' -f $prNumber, $LASTEXITCODE, ((@($update) | Where-Object { $_ }) -join ' '))
                }
                if (-not (Wait-ForChecks $prNumber $TaskId)) { throw "checks failed for PR #$prNumber" }
                $missing = @(Get-MissingRequiredChecks $prNumber)
                if ($missing.Count -gt 0) {
                    throw ('required check contexts never reported for PR #{0}: {1}' -f $prNumber, ($missing -join ', '))
                }
            }

            $changed = @(gh pr diff $prNumber --name-only 2>$null | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
            if ($task.PSObject.Properties['tooling_fix_for'] -and $task.tooling_fix_for) {
                if (-not (Test-ToolingFixDiff $changed)) {
                    $outside = @($changed | Where-Object { (([string]$_).Trim() -replace '\\', '/') -notmatch '^(scripts|docs)/' })
                    $why = if ($changed.Count -eq 0) { 'the changed-file list could not be read' } else { 'paths outside scripts/ and docs/: ' + ($outside -join ', ') }
                    throw ('tooling fix PR #{0} refused: {1}' -f $prNumber, $why)
                }
                $diffText = @(gh pr diff $prNumber 2>$null) -join "`n"
                foreach ($pattern in @('dismissibleRules =', 'standing operator approval of 2026-12-12', 'standing operator approval of 2026-12-13')) {
                    if ($diffText -match [regex]::Escape($pattern)) {
                        throw ('tooling fix PR #{0} refused: it changes the CodeQL dismissal policy ({1})' -f $prNumber, $pattern)
                    }
                }
            }

            # Read CODEOWNERS from the protected base origin/main, never the
            # checked-out task branch, so a PR cannot weaken its own guard.
            # Missing/unreadable/empty leaves an empty list (fail closed).
            $codeOwnersPatterns = @()
            try {
                $codeOwnersLines = @(& git -C $script:RepoRoot show 'origin/main:.github/CODEOWNERS' 2>$null)
                if ($LASTEXITCODE -eq 0) {
                    $codeOwnersPatterns = @(Get-CodeOwnersPatterns -Lines $codeOwnersLines)
                }
            } catch {
                $codeOwnersPatterns = @()
            }
            $mergeDecision = Get-CodeOwnersMergeDecision -ChangedPaths $changed -Patterns $codeOwnersPatterns
            if (-not [bool]$mergeDecision.AllowAutoMerge) {
                $reason = [string]$mergeDecision.Reason
                $message = 'operator block: ' + $reason
                $lock = Enter-QueueLock
                try {
                    $queue = Read-Queue
                    $current = Find-Task $queue $TaskId
                    if ($current) {
                        $current.status = 'blocked'
                        $current.last_error = $message
                        $current.claimed_at = $null
                        $current.claimed_by_pid = $null
                        Add-TaskProgressEvent $current 'codeowners-merge-refused' $reason
                        Save-Queue $queue
                    }
                } finally {
                    $lock.Dispose()
                }
                Write-RunnerLog ('    ' + $message)
                return [pscustomobject]@{ Ok = $false; Message = $message }
            }

            $mergeOutput = @(gh pr merge $prNumber --squash --delete-branch 2>&1)
            if ($LASTEXITCODE -ne 0) {
                $text = (@($mergeOutput) | Where-Object { $_ }) -join ' '
                if ($text) { Write-RunnerLog ('    PR #{0}: gh pr merge exited {1}: {2}' -f $prNumber, $LASTEXITCODE, $text) }
                throw "merge failed for PR #$prNumber"
            }
        } else {
            Write-RunnerLog ('    PR #{0} is already merged on GitHub' -f $prNumber)
        }

        # A runner-script change merged by any task (not only a tooling fix)
        # must reload the running lane. The merge path above already read the
        # PR's files on the fresh-merge branch; an already-merged PR needs its
        # file list fetched here. The reload itself stays hash-gated.
        if ($alreadyMerged -and $prNumber) {
            $changed = @(gh pr diff $prNumber --name-only 2>$null | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
        }
        if (Test-RunnerScriptChanged $changed) {
            $script:ReloadCheckPending = $true
        }

        git fetch origin --quiet
        if ($LASTEXITCODE -ne 0) { throw 'git fetch origin failed after merge' }

        $detail = if ($alreadyMerged) { "PR #$prNumber was already merged on GitHub" } else { "PR #$prNumber merged" }
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.status = 'done'
                $current.stage = 'merged'
                $current.last_error = $null
                $current.claimed_at = $null
                $current.claimed_by_pid = $null
                $current | Add-Member -NotePropertyName finished_at -NotePropertyValue (Get-UtcNow) -Force
                Add-TaskProgressEvent $current 'merged' $detail
                if ($current.PSObject.Properties['tooling_fix_for'] -and $current.tooling_fix_for) {
                    $origin = Find-Task $queue ([string]$current.tooling_fix_for)
                    if ($origin -and $origin.status -eq 'blocked') {
                        $origin.status = 'pending'
                        $origin.attempts = 0
                        $origin.claimed_at = $null
                        $origin.claimed_by_pid = $null
                        $origin.last_error = $null
                        Add-TaskProgressEvent $origin 'tooling-fix-merged' ('tooling fix {0} merged in PR #{1}; retrying' -f $current.id, $prNumber)
                    }
                }
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        Write-RunnerLog $detail 'architect' 'merged'
        return [pscustomobject]@{ Ok = $true; Message = $detail }
    } catch {
        $message = Remove-CredentialText $_.Exception.Message
        # Keep the throw site in the attempt log so triage starts at the failing
        # function instead of reproducing the delivery path from the message.
        $stack = Remove-CredentialText (([string]$_.ScriptStackTrace) -replace "`r?`n", ' | ')
        if ($stack) { Write-RunnerLog ('    delivery error: {0} ({1})' -f $message, $stack) }
        $lock = Enter-QueueLock
        try {
            $queue = Read-Queue
            $current = Find-Task $queue $TaskId
            if ($current) {
                $current.last_error = $message
                $current.claimed_at = $null
                $current.claimed_by_pid = $null
                # A failed merge-conflict repair is substantive, not a
                # transient CI flake: block it now and let triage decide.
                $conflictFailure = $message -match '^merge conflict repair failed for PR #\d+'
                $toolingFailure = $message -match '^tooling fix PR #\d+ refused'
                $followUpStop = $message -match '^PR follow-up (blocked|escalate|requested repair) for PR #\d+'
                if ($conflictFailure -or $toolingFailure -or $followUpStop -or [int]$current.attempts -ge (Get-MaxAttempts $queue)) {
                    $current.status = 'blocked'
                } else {
                    $current.status = 'pending'
                }
                Save-Queue $queue
            }
        } finally {
            $lock.Dispose()
        }
        return [pscustomobject]@{ Ok = $false; Message = $message }
    } finally {
        Pop-Location
    }
}

function Get-CodeOwnersPatterns {
    param([string[]]$Lines)
    $patterns = New-Object System.Collections.Generic.List[string]
    foreach ($line in @($Lines)) {
        if ($null -eq $line) { continue }
        $trimmed = ([string]$line).Trim()
        if (-not $trimmed) { continue }
        if ($trimmed.StartsWith('#')) { continue }
        $token = @($trimmed -split '\s+')[0]
        if (-not $token) { continue }
        $pattern = $token -replace '\\', '/'
        if ($pattern.StartsWith('./')) { $pattern = $pattern.Substring(2) }
        if ($pattern.StartsWith('/')) { $pattern = $pattern.Substring(1) }
        if (-not $pattern) { continue }
        $patterns.Add($pattern)
    }
    return [string[]]$patterns.ToArray()
}

function Test-CodeOwnersPathMatch {
    param([string]$Path, [string[]]$Patterns)
    if ($null -eq $Path) { return $false }
    $normalized = (([string]$Path).Trim() -replace '\\', '/')
    if ($normalized.StartsWith('./')) { $normalized = $normalized.Substring(2) }
    if ($normalized.StartsWith('/')) { $normalized = $normalized.Substring(1) }
    if (-not $normalized) { return $false }
    $patternList = @($Patterns | Where-Object { $null -ne $_ } | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($patternList.Count -eq 0) { return $false }
    foreach ($rawPattern in $patternList) {
        $pattern = $rawPattern -replace '\\', '/'
        if ($pattern.StartsWith('./')) { $pattern = $pattern.Substring(2) }
        if ($pattern.StartsWith('/')) { $pattern = $pattern.Substring(1) }
        if (-not $pattern) { continue }
        if ($pattern.EndsWith('/')) {
            if ($normalized.StartsWith($pattern, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
            continue
        }
        if ($pattern.Contains('*')) {
            $anchor = if ($pattern.Contains('/')) { '^' } else { '^(?:.*/)?' }
            $body = [regex]::Escape($pattern)
            $body = $body.Replace('\*\*', '.*')
            $body = $body.Replace('\*', '[^/]*')
            $regex = $anchor + $body + '$'
            if ([regex]::IsMatch($normalized, $regex, [System.Text.RegularExpressions.RegexOptions]::IgnoreCase)) { return $true }
            continue
        }
        if ([string]::Equals($normalized, $pattern, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
        if (-not $pattern.Contains('/')) {
            $leaf = $normalized.Substring($normalized.LastIndexOf('/') + 1)
            if ([string]::Equals($leaf, $pattern, [System.StringComparison]::OrdinalIgnoreCase)) { return $true }
        }
    }
    return $false
}

function Get-CodeOwnersMergeDecision {
    param([string[]]$ChangedPaths, [string[]]$Patterns)
    $patternList = @($Patterns | Where-Object { $null -ne $_ } | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
    if ($patternList.Count -eq 0) {
        return [pscustomobject]@{
            AllowAutoMerge = $false
            MatchedPaths = @()
            Reason = 'CODEOWNERS could not be read or has no patterns; refusing to auto-merge'
        }
    }
    $paths = @($ChangedPaths | Where-Object { $null -ne $_ } | ForEach-Object { (([string]$_).Trim() -replace '\\', '/') } | Where-Object { $_ })
    if ($paths.Count -eq 0) {
        return [pscustomobject]@{
            AllowAutoMerge = $false
            MatchedPaths = @()
            Reason = 'the changed-file list is empty or could not be read; refusing to auto-merge'
        }
    }
    $matched = New-Object System.Collections.Generic.List[string]
    foreach ($changedPath in $paths) {
        if (($matched -notcontains $changedPath) -and (Test-CodeOwnersPathMatch -Path $changedPath -Patterns $patternList)) {
            $matched.Add($changedPath)
        }
    }
    if ($matched.Count -gt 0) {
        $matchedPaths = [string[]]$matched.ToArray()
        return [pscustomobject]@{
            AllowAutoMerge = $false
            MatchedPaths = $matchedPaths
            Reason = ('CODEOWNERS path touched: ' + ($matchedPaths -join ', '))
        }
    }
    return [pscustomobject]@{
        AllowAutoMerge = $true
        MatchedPaths = @()
        Reason = ''
    }
}
