# Fixture-freeze guard for the flex-odbc task queue.
#
# -FixtureCommit <sha> checks that no commit after the fixture commit changed a
# frozen path (test-data/expected/, docs/test-specs/,
# tools/sqlserver-baseline/Scenarios/) unless every commit that touched the path
# carries a `Fixture-Revision:` trailer. An empty or unresolvable SHA fails
# closed. When the recorded SHA is not an ancestor of -Head, the check remaps
# it by `git patch-id --stable` or by the frozen fixture files' contents on an
# ancestor commit, logs the remapped SHA, and continues. The Fixture-Revision
# trailer rule is unchanged. -Head <ref> (default HEAD) is the tip compared
# against the fixture commit; the runner passes the task branch tip so the
# guard does not depend on which branch the lane worktree has checked out.
#
# -PrBase <ref> is the CI/PR mode: a PR that changes test-data/expected/*.json
# must also change a scenario under tools/sqlserver-baseline/Scenarios/ or add
# or remove a `# query:` line in a test-data/expected/*.csv diff.
#
# -SelfTest runs the hermetic self-tests against throwaway git repositories.
param(
    [string]$FixtureCommit = '',
    [string]$RepoRoot = (Split-Path -Parent $PSScriptRoot),
    [string]$PrBase = '',
    [string]$Head = 'HEAD',
    [switch]$SelfTest
)

#requires -Version 7

$ErrorActionPreference = 'Stop'

# A caller (for example an agent harness) may export GIT_DIR or GIT_WORK_TREE;
# git -C would then ignore -C and operate on the caller's repository instead of
# the repository selected by -RepoRoot.
foreach ($gitEnvName in @('GIT_DIR', 'GIT_WORK_TREE', 'GIT_INDEX_FILE', 'GIT_COMMON_DIR', 'GIT_PREFIX')) {
    Remove-Item -Path "Env:$gitEnvName" -ErrorAction SilentlyContinue
}

$script:FrozenPrefixes = @(
    'test-data/expected/',
    'docs/test-specs/',
    'tools/sqlserver-baseline/Scenarios/'
)

function Invoke-FixtureGit {
    param([string[]]$Arguments)
    $output = @(& git -C $RepoRoot @Arguments 2>$null)
    [pscustomobject]@{ ExitCode = $LASTEXITCODE; Output = $output }
}

function Get-NormalizedPaths {
    param([string[]]$Paths)
    @($Paths | ForEach-Object { ([string]$_).Trim() -replace '\\', '/' } | Where-Object { $_ })
}

function Test-FrozenPath([string]$Path) {
    foreach ($prefix in $script:FrozenPrefixes) {
        if ($Path.StartsWith($prefix, [System.StringComparison]::Ordinal)) { return $true }
    }
    return $false
}

function Test-FixtureTrailer([string]$Commit) {
    $message = @(& git -C $RepoRoot log -1 --format=%B $Commit 2>$null) -join "`n"
    if ($LASTEXITCODE -ne 0) { return $false }
    return [bool]($message -match '(?m)^Fixture-Revision:[ \t]*\S')
}

function Get-PathTreeEntry([string]$Commit, [string]$Path) {
    $output = @(& git -C $RepoRoot ls-tree $Commit -- $Path 2>$null)
    if ($LASTEXITCODE -ne 0) { return $null }
    return ((@($output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })) -join "`n")
}

# Tree OID of a clean merge of two commits, or '' when the merge conflicts or
# git cannot compute it. Used to recognize a merge commit whose frozen-path
# entry is exactly the clean merge of its parents, not a task revision.
function Get-CleanMergeTree([string]$Branch1, [string]$Branch2, [string]$MergeBase = '') {
    if (-not $Branch1 -or -not $Branch2) { return '' }
    $gitArgs = @('merge-tree', '--write-tree', '--no-messages')
    if ($MergeBase) { $gitArgs += ("--merge-base={0}" -f $MergeBase) }
    $gitArgs += @($Branch1, $Branch2)
    $output = @(& git -C $RepoRoot @gitArgs 2>$null)
    if ($LASTEXITCODE -ne 0) { return '' }
    $first = @($output | Select-Object -First 1)
    if ($first.Count -eq 0) { return '' }
    return ([string]$first[0]).Trim()
}

# True when the candidate commit carries the same frozen content as the
# fixture commit, apart from frozen changes inherited from main. The expected
# tree is the fixture commit's change applied on top of the main commit the
# candidate branch is based on; task commits before the fixture commit are not
# allowed to change frozen content.
function Test-EquivalentFrozenContent([string]$FixtureCommit, [string]$Candidate) {
    if (-not $FixtureCommit -or -not $Candidate) { return $false }
    $fixtureParent = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^" -f $FixtureCommit) 2>$null) | Select-Object -First 1) ?? '').Trim()
    $candidateParent = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet ("{0}^" -f $Candidate) 2>$null) | Select-Object -First 1) ?? '').Trim()
    if (-not $fixtureParent -or -not $candidateParent) { return $false }
    $upstream = ([string](@(& git -C $RepoRoot rev-parse --verify --quiet 'origin/main^{commit}' 2>$null) | Select-Object -First 1) ?? '').Trim()
    if (-not $upstream) { return $false }
    $mainBase = ([string](@(& git -C $RepoRoot merge-base $candidateParent $upstream 2>$null) | Select-Object -First 1) ?? '').Trim()
    if (-not $mainBase) { return $false }
    & git -C $RepoRoot merge-base --is-ancestor $fixtureParent $mainBase 2>$null
    if ($LASTEXITCODE -ne 0) { return $false }
    $expectedTree = Get-CleanMergeTree $FixtureCommit $mainBase $fixtureParent
    if (-not $expectedTree) { return $false }
    $want = Get-FrozenTreeSignature $FixtureCommit
    $got = Get-FrozenTreeSignature $Candidate
    $expected = Get-FrozenTreeSignature $expectedTree
    if (-not $want -or -not $got -or -not $expected) { return $false }
    return ($got -eq $expected)
}

function Get-CommitPatchId([string]$Commit) {
    if (-not $Commit) { return '' }
    $idLine = @(& git -C $RepoRoot show --no-color $Commit 2>$null | & git -C $RepoRoot patch-id --stable 2>$null)
    if ($LASTEXITCODE -ne 0 -or $idLine.Count -eq 0) { return '' }
    $parts = (([string]$idLine[0]).Trim() -split '\s+')
    if ($parts.Count -lt 1) { return '' }
    return $parts[0]
}

function Get-RangePatchIdHits([string]$WantPatch, [string]$Range, [string]$SkipCommit) {
    if (-not $WantPatch -or -not $Range) { return @() }
    $lines = @(& git -C $RepoRoot log --no-color -p $Range 2>$null | & git -C $RepoRoot patch-id --stable 2>$null)
    $hits = @()
    foreach ($line in $lines) {
        $parts = (([string]$line).Trim() -split '\s+')
        if ($parts.Count -lt 2) { continue }
        if ($parts[0] -eq $WantPatch -and $parts[1] -ne $SkipCommit) { $hits += $parts[1] }
    }
    return @($hits)
}

function Get-FrozenTreeSignature([string]$Commit) {
    $entries = @()
    foreach ($prefix in $script:FrozenPrefixes) {
        $listed = @(& git -C $RepoRoot ls-tree -r $Commit -- $prefix.TrimEnd('/') 2>$null)
        if ($LASTEXITCODE -ne 0) { return '' }
        foreach ($line in $listed) {
            $text = ([string]$line).Trim()
            if ($text) { $entries += $text }
        }
    }
    if ($entries.Count -eq 0) { return '<empty>' }
    return (($entries | Sort-Object) -join "`n")
}

function Get-HeadCandidateCommits([string]$HeadSha, [switch]$FrozenOnly) {
    $range = $HeadSha
    $upstream = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', 'origin/main^{commit}')
    if ($upstream.ExitCode -eq 0 -and $upstream.Output.Count -gt 0) {
        $range = "origin/main..$HeadSha"
    }
    $pathArgs = @('rev-list', $range)
    if ($FrozenOnly) {
        $pathArgs += '--'
        foreach ($prefix in $script:FrozenPrefixes) {
            $pathArgs += $prefix.TrimEnd('/')
        }
    }
    $listed = Invoke-FixtureGit $pathArgs
    if ($listed.ExitCode -ne 0) { return @() }
    return @($listed.Output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
}

function Find-EquivalentFixtureCommit([string]$FixtureCommit, [string]$Head) {
    $resolvedHead = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', "$Head^{commit}")
    $headSha = if ($resolvedHead.Output.Count -gt 0) { ([string]$resolvedHead.Output[0]).Trim() } else { '' }
    if ($resolvedHead.ExitCode -ne 0 -or -not $headSha) { return '' }

    $range = $headSha
    $upstream = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', 'origin/main^{commit}')
    if ($upstream.ExitCode -eq 0 -and $upstream.Output.Count -gt 0) {
        $range = "origin/main..$headSha"
    }

    $wantPatch = Get-CommitPatchId $FixtureCommit
    $patchHits = @(Get-RangePatchIdHits $wantPatch $range $FixtureCommit)
    $validPatchHits = @($patchHits | Where-Object { Test-EquivalentFrozenContent $FixtureCommit $_ })
    if ($validPatchHits.Count -eq 1) { return $validPatchHits[0] }
    if ($validPatchHits.Count -gt 1) { return '' }

    $wantFrozen = Get-FrozenTreeSignature $FixtureCommit
    if (-not $wantFrozen) { return '' }
    $fixtureParent = ([string](& git -C $RepoRoot rev-parse --verify --quiet "${FixtureCommit}^" 2>$null)).Trim()
    $wantParentFrozen = if ($fixtureParent) { Get-FrozenTreeSignature $fixtureParent } else { '' }
    $contentHits = @()
    foreach ($sha in @(Get-HeadCandidateCommits $headSha -FrozenOnly)) {
        if ($sha -eq $FixtureCommit) { continue }
        if ((Get-FrozenTreeSignature $sha) -ne $wantFrozen) { continue }
        $parent = ([string](& git -C $RepoRoot rev-parse --verify --quiet "${sha}^" 2>$null)).Trim()
        if (-not $parent) { continue }
        if ((Get-FrozenTreeSignature $parent) -ne $wantParentFrozen) { continue }
        if ((Get-FrozenTreeSignature $parent) -eq $wantFrozen) { continue }
        $contentHits += $sha
    }
    if ($contentHits.Count -eq 1) { return $contentHits[0] }
    return ''
}

function Test-UpstreamMergeCommit([string]$Commit, [string]$Path, [string]$UpstreamRef) {
    # A merge commit is exempt when its entry for the path is exactly the clean
    # merge of its two parents. A conflict resolution that takes one side's
    # whole file (for example main's) is the task's own change and is not
    # exempt. When the clean merge conflicts on some other path, the merge is
    # still exempt for this path when the branch side did not touch it and the
    # merge took the upstream parent's entry unchanged: the path is upstream
    # content, not a task fixture revision. Fail closed otherwise.
    if (-not $UpstreamRef) { return $false }
    $parentsLine = @(& git -C $RepoRoot rev-list --parents -n 1 $Commit 2>$null |
        ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ }) | Select-Object -First 1
    if (-not $parentsLine) { return $false }
    $tokens = @($parentsLine -split '\s+' | Where-Object { $_ })
    if ($tokens.Count -ne 3) { return $false }
    $mergeEntry = Get-PathTreeEntry $Commit $Path
    if ($null -eq $mergeEntry) { return $false }
    $parentList = @($tokens | Select-Object -Skip 1)
    $cleanTree = Get-CleanMergeTree $parentList[0] $parentList[1]
    if ($cleanTree) {
        $cleanEntry = Get-PathTreeEntry $cleanTree $Path
        if ([string]::IsNullOrEmpty($cleanEntry)) { return $false }
        return ($mergeEntry -eq $cleanEntry)
    }
    $upstreamParents = @()
    foreach ($parent in $parentList) {
        & git -C $RepoRoot merge-base --is-ancestor $parent $UpstreamRef 2>$null
        if ($LASTEXITCODE -eq 0) { $upstreamParents += $parent }
    }
    if ($upstreamParents.Count -ne 1) { return $false }
    $upstreamParent = $upstreamParents[0]
    $branchParent = @($parentList | Where-Object { $_ -ne $upstreamParent }) | Select-Object -First 1
    if (-not $branchParent) { return $false }
    $upstreamEntry = Get-PathTreeEntry $upstreamParent $Path
    if ($null -eq $upstreamEntry -or [string]::IsNullOrEmpty($upstreamEntry)) { return $false }
    if ($mergeEntry -ne $upstreamEntry) { return $false }
    $mergeBase = ([string](@(& git -C $RepoRoot merge-base $branchParent $upstreamParent 2>$null) | Select-Object -First 1) ?? '').Trim()
    if (-not $mergeBase) { return $false }
    $baseEntry = Get-PathTreeEntry $mergeBase $Path
    $branchEntry = Get-PathTreeEntry $branchParent $Path
    if ($null -eq $baseEntry -or $null -eq $branchEntry) { return $false }
    return ([string]$branchEntry -eq [string]$baseEntry)
}

function Invoke-FixtureCommitMode {
    if ([string]::IsNullOrWhiteSpace($FixtureCommit)) {
        Write-Output 'fixture freeze: fixture commit SHA is required (no merge-base fallback)'
        $script:FixtureFreezeExitCode = 1; return
    }
    $resolve = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', "$FixtureCommit^{commit}")
    $resolved = if ($resolve.Output.Count -gt 0) { ([string]$resolve.Output[0]).Trim() } else { '' }
    if ($resolve.ExitCode -ne 0 -or [string]::IsNullOrWhiteSpace($resolved)) {
        Write-Output ("fixture freeze: cannot resolve fixture commit '{0}'" -f $FixtureCommit)
        $script:FixtureFreezeExitCode = 1; return
    }
    $ancestor = Invoke-FixtureGit @('merge-base', '--is-ancestor', $resolved, $Head)
    if ($ancestor.ExitCode -ne 0) {
        $equivalent = Find-EquivalentFixtureCommit $resolved $Head
        if (-not $equivalent) {
            Write-Output ("fixture freeze: fixture commit {0} is not an ancestor of {1}" -f $resolved, $Head)
            $script:FixtureFreezeExitCode = 1; return
        }
        Write-Output ("fixture freeze: remapped fixture commit {0} to {1}" -f $resolved, $equivalent)
        $resolved = $equivalent
    }
    $diff = Invoke-FixtureGit @('diff', '--name-only', '--no-renames', "$resolved..$Head")
    if ($diff.ExitCode -ne 0) {
        Write-Output ("fixture freeze: cannot diff fixture commit {0}..{1}" -f $resolved, $Head)
        $script:FixtureFreezeExitCode = 1; return
    }
    $paths = @(Get-NormalizedPaths $diff.Output)
    $short = $resolved.Substring(0, [Math]::Min(12, $resolved.Length))
    # Commits reachable from origin/main are upstream, not the task's fixture
    # revisions: a merge of origin/main brings upstream frozen-path changes
    # into the range and must not require a Fixture-Revision trailer. Without
    # origin/main nothing is excluded (fail closed).
    $upstreamRef = ''
    $resolveUpstream = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', 'origin/main^{commit}')
    if ($resolveUpstream.ExitCode -eq 0 -and $resolveUpstream.Output.Count -gt 0) {
        $upstreamRef = ([string]$resolveUpstream.Output[0]).Trim()
    }
    $violations = [System.Collections.Generic.List[string]]::new()
    foreach ($path in $paths) {
        if (-not (Test-FrozenPath $path)) { continue }
        $logArgs = @('log', '--full-history', '--format=%H', "$resolved..$Head")
        if ($upstreamRef) { $logArgs += @('--not', $upstreamRef) }
        $logArgs += @('--', $path)
        $log = Invoke-FixtureGit $logArgs
        if ($log.ExitCode -ne 0) {
            $violations.Add($path)
            continue
        }
        $commits = @($log.Output | ForEach-Object { ([string]$_).Trim() } | Where-Object { $_ })
        $exempt = $true
        if ($commits.Count -eq 0 -and -not $upstreamRef) { $exempt = $false }
        foreach ($commit in $commits) {
            if ($upstreamRef -and (Test-UpstreamMergeCommit $commit $path $upstreamRef)) { continue }
            if (-not (Test-FixtureTrailer $commit)) { $exempt = $false; break }
        }
        if (-not $exempt) { $violations.Add($path) }
    }
    if ($violations.Count -gt 0) {
        $sorted = [string[]]$violations.ToArray()
        [Array]::Sort($sorted, [System.StringComparer]::Ordinal)
        foreach ($path in $sorted) {
            Write-Output ("fixture freeze: {0} changed after fixture commit {1} without a Fixture-Revision trailer" -f $path, $short)
        }
        $script:FixtureFreezeExitCode = 1; return
    }
    Write-Output ("fixture freeze passed ({0} files checked)" -f $paths.Count)
    $script:FixtureFreezeExitCode = 0; return
}

function Invoke-PrBaseMode {
    $resolve = Invoke-FixtureGit @('rev-parse', '--verify', '--quiet', "$PrBase^{commit}")
    $base = if ($resolve.Output.Count -gt 0) { ([string]$resolve.Output[0]).Trim() } else { '' }
    if ($resolve.ExitCode -ne 0 -or [string]::IsNullOrWhiteSpace($base)) {
        Write-Output ("fixture freeze: cannot resolve PR base '{0}'" -f $PrBase)
        $script:FixtureFreezeExitCode = 1; return
    }
    $diff = Invoke-FixtureGit @('diff', '--name-only', '--no-renames', "$base...HEAD")
    if ($diff.ExitCode -ne 0) {
        Write-Output ("fixture freeze: cannot compute merge-base for PR base '{0}'" -f $PrBase)
        $script:FixtureFreezeExitCode = 1; return
    }
    $paths = @(Get-NormalizedPaths $diff.Output)
    $expectedJson = @($paths | Where-Object { $_ -match '^test-data/expected/.*\.json$' })
    if ($expectedJson.Count -eq 0) {
        Write-Output ("fixture freeze passed ({0} files checked)" -f $paths.Count)
        $script:FixtureFreezeExitCode = 0; return
    }
    $scenarioChanged = @($paths | Where-Object { $_ -match '^tools/sqlserver-baseline/Scenarios/' }).Count -gt 0
    $queryLine = $false
    if (-not $scenarioChanged) {
        $csvDiff = Invoke-FixtureGit @('diff', '--no-color', '-U0', "$base...HEAD", '--', 'test-data/expected/*.csv')
        if ($csvDiff.ExitCode -eq 0) {
            $text = ($csvDiff.Output -join "`n")
            $queryLine = [bool]($text -match '(?m)^[+-]# query:')
        }
    }
    if (-not $scenarioChanged -and -not $queryLine) {
        Write-Output "fixture freeze: test-data/expected/*.json changed without a scenario change under tools/sqlserver-baseline/Scenarios/ or a '# query:' line"
        $script:FixtureFreezeExitCode = 1; return
    }
    Write-Output ("fixture freeze passed ({0} files checked)" -f $paths.Count)
    $script:FixtureFreezeExitCode = 0; return
}

function Invoke-FixtureFreezeSelfTests {
    $scriptPath = $PSCommandPath
    $temp = Join-Path ([System.IO.Path]::GetTempPath()) ('flex-odbc-freeze-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Path $temp -Force | Out-Null
    $script:FixtureFreezeFailures = 0
    # Commit identity and line endings come from the environment so each
    # throwaway repo needs no git config spawns. Restored in the finally below.
    $gitEnv = @{
        GIT_AUTHOR_NAME = 'selftest'; GIT_AUTHOR_EMAIL = 'selftest@example.invalid'
        GIT_COMMITTER_NAME = 'selftest'; GIT_COMMITTER_EMAIL = 'selftest@example.invalid'
        GIT_CONFIG_COUNT = '1'; GIT_CONFIG_KEY_0 = 'core.autocrlf'; GIT_CONFIG_VALUE_0 = 'false'
    }
    $savedGitEnv = @{}

    function New-TestRepo([string]$Name) {
        $repo = Join-Path $temp $Name
        New-Item -ItemType Directory -Path $repo -Force | Out-Null
        & git -C $repo init -q -b main 2>$null
        if ($LASTEXITCODE -ne 0) { throw "git init failed for $Name" }
        return $repo
    }

    function Add-TestCommit([string]$Repo, [string]$File, [string]$Content, [string]$Message, [string[]]$ExtraMessage = @(), [switch]$NoSha) {
        $full = Join-Path $Repo $File
        $dir = Split-Path -Parent $full
        if ($dir -and -not (Test-Path -LiteralPath $dir)) {
            New-Item -ItemType Directory -Path $dir -Force | Out-Null
        }
        Set-Content -LiteralPath $full -Value $Content -Encoding utf8
        $addOutput = @(& git -C $Repo add -- $File 2>&1)
        if ($LASTEXITCODE -ne 0) { throw "git add failed for ${File}: $($addOutput -join ' ')" }
        $commitArgs = @('-C', $Repo, 'commit', '-q', '-m', $Message)
        foreach ($line in $ExtraMessage) { $commitArgs += @('-m', $line) }
        $commitOutput = @(& git @commitArgs 2>&1)
        if ($LASTEXITCODE -ne 0) { throw "git commit failed for ${File}: $($commitOutput -join ' ')" }
        if ($NoSha) { return '' }
        return ((& git -C $Repo rev-parse HEAD) | Select-Object -First 1).Trim()
    }

    function Invoke-Freeze([string[]]$Arguments) {
        $params = @{}
        for ($i = 0; $i -lt $Arguments.Count; $i += 2) {
            $params[$Arguments[$i].TrimStart('-')] = $Arguments[$i + 1]
        }
        $output = @(& $scriptPath @params 2>&1)
        $code = $LASTEXITCODE
        [pscustomobject]@{ Code = $code; Output = @($output | ForEach-Object { [string]$_ }) }
    }

    function Assert-Case([string]$Name, [bool]$Condition, [string]$Detail) {
        if ($Condition) {
            Write-Output "PASS $Name"
        } else {
            Write-Output "FAIL ${Name}: $Detail"
            $script:FixtureFreezeFailures++
        }
    }

    try {
        foreach ($name in $gitEnv.Keys) {
            $savedGitEnv[$name] = [Environment]::GetEnvironmentVariable($name)
            [Environment]::SetEnvironmentVariable($name, $gitEnv[$name])
        }
        # --- clean ----------------------------------------------------------
        $repo = New-TestRepo 'clean'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'sdk/x.rs' 'fn main() {}' 'implementation' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'clean' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'fixture freeze passed \(1 files checked\)') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- freeze-violation ----------------------------------------------
        $repo = New-TestRepo 'violation'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'freeze-violation' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'test-data/expected/function-baselines\.json changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- trailer-exemption ---------------------------------------------
        $repo = New-TestRepo 'trailer'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'recapture' @('Fixture-Revision: recapture after spec fix') -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'trailer-exemption' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- trailer-other-commit ------------------------------------------
        $repo = New-TestRepo 'trailer-other'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'sdk/other.rs' 'x' 'other' @('Fixture-Revision: unrelated') -NoSha
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'trailer-other-commit' ($r.Code -eq 1) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- spec-change ----------------------------------------------------
        $repo = New-TestRepo 'spec'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# spec' 'spec change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'spec-change' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-1/x\.md') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- scenario-change ------------------------------------------------
        $repo = New-TestRepo 'scenario'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'tools/sqlserver-baseline/Scenarios/Foo.cs' 'class Foo {}' 'scenario change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'scenario-change' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'tools/sqlserver-baseline/Scenarios/Foo\.cs') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- empty-fixture-commit ------------------------------------------
        $r = Invoke-Freeze @('-FixtureCommit', '', '-RepoRoot', $repo)
        Assert-Case 'empty-fixture-commit' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'no merge-base fallback') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- unresolvable-fixture-commit -----------------------------------
        $r = Invoke-Freeze @('-FixtureCommit', 'deadbeefdeadbeefdeadbeefdeadbeefdeadbeef', '-RepoRoot', $repo)
        Assert-Case 'unresolvable-fixture-commit' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'cannot resolve fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- not-ancestor ---------------------------------------------------
        $repo = New-TestRepo 'not-ancestor'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b other
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'not-ancestor' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- rebased-equivalent --------------------------------------------
        $repo = New-TestRepo 'rebased-equivalent'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# fixture spec' 'fixture commit'
        Add-TestCommit $repo 'sdk/impl.rs' 'impl' 'implementation' -NoSha
        $oldTip = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        & git -C $repo cherry-pick $fixture 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'rebased-equivalent: fixture cherry-pick failed' }
        $newFixture = ((& git -C $repo rev-parse HEAD) | Select-Object -First 1).Trim()
        & git -C $repo cherry-pick $oldTip 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'rebased-equivalent: implementation cherry-pick failed' }
        Assert-Case 'rebased-equivalent-rewritten' ($newFixture -ne $fixture) 'the rewrite must change the fixture SHA'
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'rebased-equivalent' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'remapped fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- rebased-changed-without-trailer --------------------------------
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# changed spec' 'spec change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'rebased-changed-without-trailer' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-1/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- patch-id-frozen-content ----------------------------------------
        # A patch-id match is not enough when the rewritten fixture commit
        # carries different frozen content (a frozen edit moved before the
        # fixture commit).
        $repo = New-TestRepo 'patch-id-frozen-content'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'base' 'base spec' -NoSha
        Add-TestCommit $repo 'docs/test-specs/phase-1/y.md' 'base' 'base other spec' -NoSha
        & git -C $repo checkout -q -b feat/ff
        Add-TestCommit $repo 'docs/test-specs/phase-1/y.md' 'pre' 'pre-fixture frozen edit' -NoSha
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        Add-TestCommit $repo 'docs/test-specs/phase-1/y.md' 'other' 'rewritten pre-fixture frozen edit' -NoSha
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'fixture' 'fixture commit' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'patch-id-frozen-content' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- patch-id-main-frozen-change ------------------------------------
        # A legitimate rewrite onto main that changed a different frozen file
        # keeps the fixture frozen content plus main's change; it remaps.
        $repo = New-TestRepo 'patch-id-main-frozen-change'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'base' 'base spec' -NoSha
        Add-TestCommit $repo 'docs/test-specs/phase-1/y.md' 'base' 'base other spec' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/y.md' 'main' 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        & git -C $repo cherry-pick $fixture 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'patch-id-main-frozen-change: cherry-pick failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'patch-id-main-frozen-change' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'remapped fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- patch-id-frozen-conflict ---------------------------------------
        # A rewrite that resolves a frozen-file conflict by keeping the fixture
        # side is not equivalent to the clean merge; the remap fails closed.
        $repo = New-TestRepo 'patch-id-frozen-conflict'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'base' 'base spec' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' 'main' 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        Set-Content -LiteralPath (Join-Path $repo 'docs/test-specs/phase-1/x.md') -Value 'fixture' -Encoding utf8
        & git -C $repo add -- 'docs/test-specs/phase-1/x.md'
        & git -C $repo commit -q -m 'fixture commit'
        if ($LASTEXITCODE -ne 0) { throw 'patch-id-frozen-conflict: commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'patch-id-frozen-conflict' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- content-equivalent ---------------------------------------------
        # Same frozen delta, extra non-frozen files so patch-id does not match.
        $repo = New-TestRepo 'content-equivalent'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# fixture spec' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        $specPath = Join-Path $repo 'docs/test-specs/phase-1/x.md'
        $implPath = Join-Path $repo 'sdk/impl.rs'
        New-Item -ItemType Directory -Path (Split-Path -Parent $specPath) -Force | Out-Null
        Set-Content -LiteralPath $specPath -Value '# fixture spec' -Encoding utf8
        Set-Content -LiteralPath $implPath -Value 'impl' -Encoding utf8
        & git -C $repo add -- 'docs/test-specs/phase-1/x.md' 'sdk/impl.rs'
        & git -C $repo commit -q -m 'fixture and impl'
        if ($LASTEXITCODE -ne 0) { throw 'content-equivalent: commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'content-equivalent' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'remapped fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- content-revert -------------------------------------------------
        # A later commit restores the fixture frozen tree after an extra frozen
        # edit. Parent frozen signatures differ, so the remap must fail closed.
        $repo = New-TestRepo 'content-revert'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# fixture spec' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        $xPath = Join-Path $repo 'docs/test-specs/phase-1/x.md'
        $yPath = Join-Path $repo 'docs/test-specs/phase-1/y.md'
        New-Item -ItemType Directory -Path (Split-Path -Parent $xPath) -Force | Out-Null
        Set-Content -LiteralPath $xPath -Value '# fixture spec' -Encoding utf8
        Set-Content -LiteralPath $yPath -Value 'other' -Encoding utf8
        & git -C $repo add -- 'docs/test-specs/phase-1/x.md' 'docs/test-specs/phase-1/y.md'
        & git -C $repo commit -q -m 'amended fixture'
        Remove-Item -LiteralPath $yPath -Force
        & git -C $repo add -- 'docs/test-specs/phase-1/y.md'
        & git -C $repo commit -q -m 'restore extra spec'
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'content-revert' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- patch-id-ambiguous ---------------------------------------------
        $repo = New-TestRepo 'patch-id-ambiguous'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# fixture spec' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q -B feat/ff main
        & git -C $repo cherry-pick $fixture 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'patch-id-ambiguous: first cherry-pick failed' }
        & git -C $repo revert --no-edit HEAD 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'patch-id-ambiguous: revert failed' }
        & git -C $repo cherry-pick $fixture 2>$null | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'patch-id-ambiguous: second cherry-pick failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'patch-id-ambiguous' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- head-ref -------------------------------------------------------
        # The runner passes the task branch tip so the guard does not depend on
        # which branch the lane worktree has checked out.
        $repo = New-TestRepo 'head-ref'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'sdk/impl.rs' 'impl' 'implementation' -NoSha
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'sdk/main.rs' 'main' 'main change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-Head', 'feat/ff', '-RepoRoot', $repo)
        Assert-Case 'head-ref' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'fixture freeze passed \(1 files checked\)') ("exit $($r.Code): $($r.Output -join ' | ')")
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'head-ref-default' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of HEAD') ("exit $($r.Code): $($r.Output -join ' | ')")
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-Head', 'no-such-ref', '-RepoRoot', $repo)
        Assert-Case 'head-ref-unresolvable' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'is not an ancestor of no-such-ref') ("exit $($r.Code): $($r.Output -join ' | ')")
        & git -C $repo checkout -q feat/ff
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-Head', 'feat/ff', '-RepoRoot', $repo)
        Assert-Case 'head-ref-violation' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'test-data/expected/function-baselines\.json changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge -------------------------------------------------
        # A merge of origin/main brings upstream frozen-path changes into the
        # range; they are not the task's fixture revisions and need no trailer.
        $repo = New-TestRepo 'upstream-merge'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'sdk/impl.rs' 'impl' 'implementation' -NoSha
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-7/x.md' '# upstream spec' 'upstream spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge: git merge failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-clean-shared ------------------------------------
        # Both sides edit different parts of the same frozen file; git merges
        # cleanly. The merge entry differs from both parents but equals the
        # clean merge result, so it is not a task fixture revision.
        $repo = New-TestRepo 'upstream-merge-clean-shared'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' "a`nb`nc" 'base spec' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' "a`nb`nc`nfeat" 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' "main`na`nb`nc" 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-clean-shared: git merge failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-clean-shared' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-own-violation -----------------------------------
        Add-TestCommit $repo 'docs/test-specs/phase-4/spec.md' '# own spec' 'own spec change' -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-own-violation' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-4/spec\.md changed after fixture commit' -and ($r.Output -join "`n") -notmatch 'phase-7/x\.md') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-own-trailer -------------------------------------
        $repo = New-TestRepo 'upstream-merge-trailer'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-7/x.md' '# upstream spec' 'upstream spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-trailer: git merge failed' }
        Add-TestCommit $repo 'docs/test-specs/phase-4/spec.md' '# own spec' 'own spec change' @('Fixture-Revision: spec correction') -NoSha
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-own-trailer' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-conflict ----------------------------------------
        # A merge resolution that changes a frozen path is the task's own
        # change and still needs a trailer.
        $repo = New-TestRepo 'upstream-merge-conflict'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# feat' 'feat spec change' @('Fixture-Revision: feat spec change') -NoSha
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# main' 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main *> $null
        if ($LASTEXITCODE -eq 0) { throw 'upstream-merge-conflict: expected a merge conflict' }
        Set-Content -LiteralPath (Join-Path $repo 'docs/test-specs/phase-1/x.md') -Value '# resolved' -Encoding utf8
        & git -C $repo add -- 'docs/test-specs/phase-1/x.md' 2>$null
        & git -C $repo commit -q -m 'merge main' 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-conflict: resolution commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-conflict' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-1/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-take-main ---------------------------------------
        # Resolving a conflict by taking main's whole file drops the task's
        # fixture change; it is not a clean merge and still needs a trailer.
        $repo = New-TestRepo 'upstream-merge-take-main'
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# feat' 'fixture commit'
        & git -C $repo checkout -q main
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# main' 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main *> $null
        if ($LASTEXITCODE -eq 0) { throw 'upstream-merge-take-main: expected a merge conflict' }
        Set-Content -LiteralPath (Join-Path $repo 'docs/test-specs/phase-1/x.md') -Value '# main' -Encoding utf8
        & git -C $repo add -- 'docs/test-specs/phase-1/x.md' 2>$null
        & git -C $repo commit -q -m 'merge main' 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-take-main: resolution commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-take-main' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-1/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-conflict-other-path -----------------------------
        # The merge conflicts on an unrelated non-frozen path; the branch did
        # not touch the frozen path and the merge takes the upstream entry
        # unchanged. The frozen path is upstream content, not a task revision.
        $repo = New-TestRepo 'upstream-merge-conflict-other-path'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open" 'base items' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open`nB,open" 'branch items' -NoSha
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,resolved" 'main items' -NoSha
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-7/x.md' '# upstream spec' 'upstream spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main *> $null
        if ($LASTEXITCODE -eq 0) { throw 'upstream-merge-conflict-other-path: expected a merge conflict' }
        Set-Content -LiteralPath (Join-Path $repo 'docs/tracking/items.csv') -Value "id,state`nA,resolved`nB,open" -Encoding utf8
        & git -C $repo add -- 'docs/tracking/items.csv' 2>$null
        & git -C $repo commit -q -m 'merge main' 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-conflict-other-path: resolution commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-conflict-other-path' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-conflict-other-path-take-main -------------------
        # Same unrelated conflict, but the branch had its own fixture change to
        # the frozen path and the merge resolution takes upstream's entry,
        # dropping it. That is the task's own change and still needs a trailer.
        $repo = New-TestRepo 'upstream-merge-conflict-other-path-take-main'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open" 'base items' -NoSha
        Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# base' 'base spec' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# feat' 'fixture commit'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open`nB,open" 'branch items' -NoSha
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,resolved" 'main items' -NoSha
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-1/x.md' '# main' 'main spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main *> $null
        if ($LASTEXITCODE -eq 0) { throw 'upstream-merge-conflict-other-path-take-main: expected a merge conflict' }
        Set-Content -LiteralPath (Join-Path $repo 'docs/tracking/items.csv') -Value "id,state`nA,resolved`nB,open" -Encoding utf8
        Set-Content -LiteralPath (Join-Path $repo 'docs/test-specs/phase-1/x.md') -Value '# main' -Encoding utf8
        & git -C $repo add -- 'docs/tracking/items.csv' 'docs/test-specs/phase-1/x.md' 2>$null
        & git -C $repo commit -q -m 'merge main' 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-conflict-other-path-take-main: resolution commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-conflict-other-path-take-main' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-1/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-conflict-other-path-edit ------------------------
        # The branch did not touch the frozen path, but the merge resolution
        # edits it relative to the upstream parent. That is the task's own
        # change and still needs a trailer.
        $repo = New-TestRepo 'upstream-merge-conflict-other-path-edit'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open" 'base items' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,open`nB,open" 'branch items' -NoSha
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'docs/tracking/items.csv' "id,state`nA,resolved" 'main items' -NoSha
        $mainTip = Add-TestCommit $repo 'docs/test-specs/phase-7/x.md' '# upstream spec' 'upstream spec change'
        & git -C $repo update-ref refs/remotes/origin/main $mainTip
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main *> $null
        if ($LASTEXITCODE -eq 0) { throw 'upstream-merge-conflict-other-path-edit: expected a merge conflict' }
        Set-Content -LiteralPath (Join-Path $repo 'docs/tracking/items.csv') -Value "id,state`nA,resolved`nB,open" -Encoding utf8
        Set-Content -LiteralPath (Join-Path $repo 'docs/test-specs/phase-7/x.md') -Value '# edited during merge' -Encoding utf8
        & git -C $repo add -- 'docs/tracking/items.csv' 'docs/test-specs/phase-7/x.md' 2>$null
        & git -C $repo commit -q -m 'merge main' 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-conflict-other-path-edit: resolution commit failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-conflict-other-path-edit' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-7/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- upstream-merge-no-origin ---------------------------------------
        # Without origin/main nothing is excluded (fail closed).
        $repo = New-TestRepo 'upstream-merge-no-origin'
        Add-TestCommit $repo 'sdk/base.txt' 'base' 'base' -NoSha
        & git -C $repo checkout -q -b feat/ff
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        & git -C $repo checkout -q main
        Add-TestCommit $repo 'docs/test-specs/phase-7/x.md' '# upstream spec' 'upstream spec change' -NoSha
        & git -C $repo checkout -q feat/ff
        & git -C $repo merge -q --no-edit main 2>$null
        if ($LASTEXITCODE -ne 0) { throw 'upstream-merge-no-origin: git merge failed' }
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'upstream-merge-no-origin' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'docs/test-specs/phase-7/x\.md changed after fixture commit') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- fixture-equals-head -------------------------------------------
        $repo = New-TestRepo 'head'
        $fixture = Add-TestCommit $repo 'sdk/fixture.txt' 'fixture' 'fixture commit'
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-RepoRoot', $repo)
        Assert-Case 'fixture-equals-head' ($r.Code -eq 0 -and ($r.Output -join "`n") -match 'fixture freeze passed \(0 files checked\)') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-json-only ---------------------------------------------------
        $repo = New-TestRepo 'pr-json-only'
        $base = Add-TestCommit $repo 'sdk/base.txt' 'base' 'base'
        & git -C $repo checkout -q -b pr
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        $r = Invoke-Freeze @('-PrBase', $base, '-RepoRoot', $repo)
        Assert-Case 'ci-json-only' ($r.Code -eq 1 -and ($r.Output -join "`n") -match "test-data/expected/\*\.json changed without a scenario change") ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-json-scenario ----------------------------------------------
        $repo = New-TestRepo 'pr-json-scenario'
        $base = Add-TestCommit $repo 'sdk/base.txt' 'base' 'base'
        & git -C $repo checkout -q -b pr
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        Add-TestCommit $repo 'tools/sqlserver-baseline/Scenarios/Foo.cs' 'class Foo {}' 'scenario change' -NoSha
        $r = Invoke-Freeze @('-PrBase', $base, '-RepoRoot', $repo)
        Assert-Case 'ci-json-scenario' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-json-query-line --------------------------------------------
        $repo = New-TestRepo 'pr-json-query'
        $base = Add-TestCommit $repo 'sdk/base.txt' 'base' 'base'
        & git -C $repo checkout -q -b pr
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        Add-TestCommit $repo 'test-data/expected/query.csv' "# query: SELECT 1`nvalue`n1" 'query change' -NoSha
        $r = Invoke-Freeze @('-PrBase', $base, '-RepoRoot', $repo)
        Assert-Case 'ci-json-query-line' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-json-csv-row -----------------------------------------------
        $repo = New-TestRepo 'pr-json-csv-row'
        $base = Add-TestCommit $repo 'test-data/expected/query.csv' "value`n1" 'base csv'
        & git -C $repo checkout -q -b pr
        Add-TestCommit $repo 'test-data/expected/function-baselines.json' '{}' 'baseline change' -NoSha
        Add-TestCommit $repo 'test-data/expected/query.csv' "value`n2" 'csv row change' -NoSha
        $r = Invoke-Freeze @('-PrBase', $base, '-RepoRoot', $repo)
        Assert-Case 'ci-json-csv-row' ($r.Code -eq 1) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-csv-only ----------------------------------------------------
        $repo = New-TestRepo 'pr-csv-only'
        $base = Add-TestCommit $repo 'test-data/expected/query.csv' "value`n1" 'base csv'
        & git -C $repo checkout -q -b pr
        Add-TestCommit $repo 'test-data/expected/query.csv' "value`n2" 'csv row change' -NoSha
        $r = Invoke-Freeze @('-PrBase', $base, '-RepoRoot', $repo)
        Assert-Case 'ci-csv-only' ($r.Code -eq 0) ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-unresolvable-base ------------------------------------------
        $r = Invoke-Freeze @('-PrBase', 'no-such-ref-xyz', '-RepoRoot', $repo)
        Assert-Case 'ci-unresolvable-base' ($r.Code -eq 1 -and ($r.Output -join "`n") -match 'cannot resolve PR base') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- both-modes -----------------------------------------------------
        $r = Invoke-Freeze @('-FixtureCommit', $fixture, '-PrBase', 'main', '-RepoRoot', $repo)
        Assert-Case 'both-modes' ($r.Code -eq 2 -and ($r.Output -join "`n") -match 'pass exactly one of -FixtureCommit or -PrBase') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- neither-mode ---------------------------------------------------
        $r = Invoke-Freeze @('-RepoRoot', $repo)
        Assert-Case 'neither-mode' ($r.Code -eq 2 -and ($r.Output -join "`n") -match 'pass exactly one of -FixtureCommit or -PrBase') ("exit $($r.Code): $($r.Output -join ' | ')")

        # --- ci-workflow-pr-base --------------------------------------------
        # The repository's CI workflow runs -PrBase on pull_request events.
        # Read the workflow from the repository that owns this script.
        $repoRoot = Split-Path -Parent $PSScriptRoot
        $workflowPath = Join-Path $repoRoot '.github/workflows/ci.yml'
        $workflowText = if (Test-Path -LiteralPath $workflowPath) {
            Get-Content -Raw -LiteralPath $workflowPath
        } else {
            ''
        }
        $workflowLines = @($workflowText -split "\r?\n")
        $stepBlocks = @()
        for ($i = 0; $i -lt $workflowLines.Count; $i++) {
            if ($workflowLines[$i] -notmatch 'check-fixture-freeze\.ps1') { continue }
            $start = $i
            while ($start -gt 0 -and $workflowLines[$start] -notmatch '^\s*-\s+name:') { $start-- }
            $end = $start + 1
            while ($end -lt $workflowLines.Count -and
                $workflowLines[$end] -notmatch '^\s*-\s+[A-Za-z]' -and
                $workflowLines[$end] -notmatch '^\S') {
                $end++
            }
            $stepBlocks += (@($workflowLines[$start..($end - 1)] -join "`n"))
        }
        $prBaseStep = @($stepBlocks | Where-Object {
            $_ -match '-PrBase' -and
            $_ -match 'github\.event\.pull_request\.base\.sha' -and
            $_ -match "github\.event_name\s*==\s*'pull_request'"
        })
        Assert-Case 'ci-workflow-pr-base' ($prBaseStep.Count -gt 0) ("workflow steps checked: $($stepBlocks.Count)")
    } finally {
        try {
            if (Test-Path -LiteralPath $temp) {
                Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
            }
        } finally {
            foreach ($name in $savedGitEnv.Keys) {
                [Environment]::SetEnvironmentVariable($name, $savedGitEnv[$name])
            }
        }
    }
}

if ($SelfTest) {
    Invoke-FixtureFreezeSelfTests
    if ($script:FixtureFreezeFailures -gt 0) { exit 1 }
    exit 0
}

$fixtureBound = $PSBoundParameters.ContainsKey('FixtureCommit')
$prBound = $PSBoundParameters.ContainsKey('PrBase')
if (($fixtureBound -and $prBound) -or (-not $fixtureBound -and -not $prBound)) {
    Write-Output 'fixture freeze: pass exactly one of -FixtureCommit or -PrBase'
    exit 2
}
$script:FixtureFreezeExitCode = 0
if ($fixtureBound) {
    Invoke-FixtureCommitMode
} else {
    Invoke-PrBaseMode
}
exit $script:FixtureFreezeExitCode
