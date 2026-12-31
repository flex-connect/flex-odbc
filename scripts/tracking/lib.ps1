# Shared parsing and view rendering for the tracking item store.
#
# The canonical store is `docs/tracking/items/<YYYY-MM>/<id>.md`: YAML-style
# frontmatter between `---` lines, then the item body as markdown bullets.
# Items are bucketed by month (the item's `date` month). Views are generated
# from the store by `scripts/update-tracking.ps1` and verified by
# `scripts/check-tracking.ps1`. Dot-source this file; it defines functions only.

$script:TrackingStates = @('open', 'pending', 'doing', 'deferred', 'blocked', 'disputed', 'accepted', 'resolved', 'wontfix')
$script:TrackingTerminalStates = @('resolved', 'wontfix')
$script:TrackingKinds = @('def', 'grooming', 'task', 'issue')
$script:TrackingPriorities = @('high', 'medium', 'low')
$script:TrackingEfforts = @('S', 'M', 'L')
$script:TrackingStateRank = @{ open = 0; doing = 1; pending = 2; blocked = 3; disputed = 4; deferred = 5; accepted = 6; resolved = 7; wontfix = 8 }
$script:TrackingPriorityRank = @{ high = 0; medium = 1; low = 2; '' = 3 }

function Get-TrackingItems {
    param([string]$Root)

    $dir = Join-Path $Root 'docs/tracking/items'
    $items = [System.Collections.Generic.List[object]]::new()
    if (-not (Test-Path -LiteralPath $dir)) { return $items }
    foreach ($file in (Get-ChildItem -LiteralPath $dir -Filter '*.md' -File -Recurse | Sort-Object FullName)) {
        $relative = ([System.IO.Path]::GetRelativePath($dir, $file.FullName) -replace '\\', '/')
        $parts = @($relative -split '/')
        if ($parts.Count -ne 2) {
            throw "tracking item $relative must live in docs/tracking/items/<YYYY-MM>/"
        }
        $text = [System.IO.File]::ReadAllText($file.FullName) -replace "`r`n", "`n"
        $lines = $text -split "`n"
        if ($lines.Count -lt 3 -or $lines[0].Trim() -ne '---') {
            throw "tracking item $relative has no frontmatter"
        }
        $end = -1
        for ($i = 1; $i -lt $lines.Count; $i++) {
            if ($lines[$i].Trim() -eq '---') { $end = $i; break }
        }
        if ($end -lt 0) { throw "tracking item $relative has no closing frontmatter delimiter" }
        $fm = @{}
        for ($i = 1; $i -lt $end; $i++) {
            $line = $lines[$i]
            if (-not $line.Trim()) { continue }
            $colon = $line.IndexOf(':')
            if ($colon -lt 1) { throw "tracking item $relative has a malformed frontmatter line: $line" }
            $key = $line.Substring(0, $colon).Trim().ToLowerInvariant()
            $value = $line.Substring($colon + 1).Trim()
            $fm[$key] = $value
        }
        $bodyLines = @()
        if ($end + 1 -lt $lines.Count) { $bodyLines = @($lines[($end + 1)..($lines.Count - 1)]) }
        $start = 0
        while ($start -lt $bodyLines.Count -and -not $bodyLines[$start].Trim()) { $start++ }
        $stop = $bodyLines.Count - 1
        while ($stop -ge $start -and -not $bodyLines[$stop].Trim()) { $stop-- }
        $body = if ($stop -ge $start) { ($bodyLines[$start..$stop]) -join "`n" } else { '' }
        $order = 0
        if ($fm.ContainsKey('order') -and $fm['order']) { $order = [int]$fm['order'] }
        $items.Add([pscustomobject]@{
                Id         = [string]$fm['id']
                Kind       = [string]$fm['kind']
                State      = [string]$fm['state']
                StatusText = [string]$fm['status_text']
                Title      = [string]$fm['title']
                Date       = [string]$fm['date']
                Track      = [string]$fm['track']
                Order      = $order
                Priority   = [string]$fm['priority']
                Effort     = [string]$fm['effort']
                Rationale  = [string]$fm['rationale']
                Evidence   = [string]$fm['evidence']
                Action     = [string]$fm['action']
                Summary    = [string]$fm['summary']
                Source     = [string]$fm['source']
                Updated    = [string]$fm['updated']
                Plan       = [string]$fm['plan']
                Body       = $body
                Path       = $file.FullName
                FileName   = $file.Name
                Bucket     = $parts[0]
                Relative   = $relative
            })
    }
    return $items
}

function Get-TrackingBodyField {
    param([string]$Body, [string]$Name)

    $lines = $Body -split "`n"
    for ($i = 0; $i -lt $lines.Count; $i++) {
        if ($lines[$i] -match ('^- ' + [regex]::Escape($Name) + ':\s*(.*)$')) {
            $value = $Matches[1].Trim()
            $j = $i + 1
            while ($j -lt $lines.Count -and $lines[$j] -match '^\s+\S' -and $lines[$j] -notmatch '^- ') {
                $value = ($value + ' ' + $lines[$j].Trim()).Trim()
                $j++
            }
            return $value
        }
    }
    return ''
}

function Get-TrackingFunction {
    param($Item)
    return (Get-TrackingBodyField -Body $Item.Body -Name 'Function')
}

function Get-TrackingTaskIds {
    param($Item)
    $raw = Get-TrackingBodyField -Body $Item.Body -Name 'Task'
    if (-not $raw) { return @() }
    return @($raw -split '[,\s]+' | ForEach-Object { $_.Trim().Trim('`', '.', ';') } | Where-Object { $_ })
}

function Get-TrackingPrNumbers {
    param($Item)
    $raw = Get-TrackingBodyField -Body $Item.Body -Name 'PR'
    if (-not $raw) { return @() }
    return @([regex]::Matches($raw, '#?(\d+)') | ForEach-Object { [int]$_.Groups[1].Value })
}

# Return the item text with the PR link recorded: `- PR: #NNNN` (and
# `- Task: <taskId>` when the closing task id differs from the item id) before
# the first `- Resolved` bullet, `PR #NNNN` appended to status_text, and
# `updated:` set to $Today. Returns the original text when the item is not
# terminal or already carries the link.
function Add-TrackingPrLink {
    param(
        [string]$Text,
        [string]$ItemId = '',
        [string]$TaskId = '',
        [string]$PrNumber,
        [string]$Today = ''
    )
    if (-not $Text -or -not $PrNumber -or $PrNumber -notmatch '^\d+$') { return $Text }
    $normalized = $Text -replace "`r`n", "`n"
    if ($normalized -notmatch '(?s)^---\n(.*?)\n---\n(.*)$') { return $Text }
    $fm = $Matches[1]
    $body = $Matches[2]
    $state = ''
    if ($fm -match '(?m)^state:\s*(\S+)\s*$') { $state = $Matches[1].Trim() }
    if ($script:TrackingTerminalStates -notcontains $state) { return $Text }
    if (-not $Today) { $Today = [DateTime]::UtcNow.ToString('yyyy-MM-dd') }
    $fmLines = $fm -split "`n"
    $fmChanged = $false
    for ($i = 0; $i -lt $fmLines.Count; $i++) {
        if ($fmLines[$i] -match '^status_text:\s*(.*)$') {
            $st = $Matches[1]
            # status_text already naming a different PR means the item is
            # linked elsewhere; do not add a second number.
            if ($st -match 'PR #(\d+)' -and $Matches[1] -ne $PrNumber) { return $Text }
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
    # An item that already carries a PR link is left as it is: a second link
    # would contradict the first, and status_text must not name two PRs.
    if ($hasPr) { return $Text }
    $insert = @()
    if ($TaskId -and $ItemId -and $ItemId -ne $TaskId -and -not $hasTask) { $insert += ('- Task: ' + $TaskId) }
    $insert += ('- PR: #' + $PrNumber)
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
    if ($newText -eq $normalized) { return $Text }
    return $newText
}

function Get-TrackingStatusText {
    param($Item)
    if ($Item.StatusText) { return $Item.StatusText }
    return $Item.State
}

function Get-TrackingSummary {
    param($Item)
    if ($Item.Summary) { return $Item.Summary }
    $needed = Get-TrackingBodyField -Body $Item.Body -Name 'Needed'
    if ($needed) { return $needed }
    return $Item.Title
}

function ConvertTo-TrackingCsvField {
    param([string]$Text)
    if ($null -eq $Text) { return '' }
    if ($Text -match '[",\r\n]') {
        return '"' + $Text.Replace('"', '""') + '"'
    }
    return $Text
}

function Sort-TrackingItems {
    param($Items)
    return @($Items | Sort-Object `
            @{ Expression = { $script:TrackingStateRank[$_.State] }; Ascending = $true }, `
            @{ Expression = { $script:TrackingPriorityRank[$_.Priority] }; Ascending = $true }, `
            @{ Expression = { $_.Date }; Descending = $true }, `
            @{ Expression = { $_.Id }; Ascending = $true })
}

function Get-TrackingViews {
    param($Items)

    $views = [ordered]@{}
    $all = @($Items)

    # items.csv: one line per item.
    $csv = [System.Text.StringBuilder]::new()
    [void]$csv.Append("id,kind,state,track,priority,effort,date,title,task,pr,plan,updated`n")
    foreach ($item in (Sort-TrackingItems -Items $all)) {
        $fields = @(
            $item.Id, $item.Kind, $item.State, $item.Track, $item.Priority, $item.Effort,
            $item.Date, $item.Title,
            (Get-TrackingBodyField -Body $item.Body -Name 'Task'),
            (Get-TrackingBodyField -Body $item.Body -Name 'PR'),
            $item.Plan, $item.Updated
        )
        [void]$csv.Append((($fields | ForEach-Object { ConvertTo-TrackingCsvField -Text ([string]$_) }) -join ',') + "`n")
    }
    $views['docs/tracking/items.csv'] = $csv.ToString()

    # open.md: non-terminal DEF items in the condensed format.
    $open = [System.Text.StringBuilder]::new()
    [void]$open.Append("# Deferred work — open items`n`n")
    [void]$open.Append("Open items only. Full history and detail: ``docs/deferred/archive/YYYY-MM.md``.`n")
    [void]$open.Append("Record new items in this file using the format in ``docs/deferred.md``.`n`n")
    $openItems = @($all | Where-Object { $_.Kind -eq 'def' -and $script:TrackingTerminalStates -notcontains $_.State } |
            Sort-Object @{ Expression = { $_.Date }; Descending = $true }, @{ Expression = { $_.Order }; Ascending = $true }, @{ Expression = { $_.Id }; Ascending = $true })
    $openEntries = [System.Collections.Generic.List[string]]::new()
    foreach ($item in $openItems) {
        $month = $item.Date.Substring(0, 7)
        $entry = @(
            ("### {0} — {1} — {2}" -f $item.Id, $item.Title, (Get-TrackingStatusText -Item $item)),
            ("- Function: {0}" -f (Get-TrackingFunction -Item $item)),
            ("- Needed: {0}" -f (Get-TrackingSummary -Item $item)),
            # The id-only Detail anchor is dashboard-only: backlog_scan.py
            # resolves it to the GitHub heading slug in memory and validates
            # the written id-only anchor, target path, and heading.
            ("- Detail: ``docs/deferred/archive/{0}.md#{1}``" -f $month, $item.Id.ToLowerInvariant())
        ) -join "`n"
        $openEntries.Add($entry)
    }
    [void]$open.Append(($openEntries -join "`n`n"))
    if ($openEntries.Count -gt 0) { [void]$open.Append("`n") }
    $views['docs/deferred/open.md'] = $open.ToString()

    # archive/YYYY-MM.md: every DEF item, grouped by item month.
    $months = @($all | Where-Object { $_.Kind -eq 'def' } | ForEach-Object { $_.Date.Substring(0, 7) } | Sort-Object -Unique -Descending)
    foreach ($month in $months) {
        $monthItems = @($all | Where-Object { $_.Kind -eq 'def' -and $_.Date.Substring(0, 7) -eq $month } |
                Sort-Object @{ Expression = { $_.Date }; Descending = $true }, @{ Expression = { $_.Order }; Ascending = $true }, @{ Expression = { $_.Id }; Ascending = $true })
        $entries = [System.Collections.Generic.List[string]]::new()
        foreach ($item in $monthItems) {
            $entries.Add(("### {0} — {1} — {2}`n{3}" -f $item.Id, $item.Title, (Get-TrackingStatusText -Item $item), $item.Body))
        }
        $archive = [System.Text.StringBuilder]::new()
        [void]$archive.Append("# Deferred work archive — $month`n`n")
        [void]$archive.Append("Full record of deferred items, grouped by item date (newest first).`n`n")
        [void]$archive.Append(($entries -join "`n`n"))
        [void]$archive.Append("`n")
        $views["docs/deferred/archive/$month.md"] = $archive.ToString()
    }

    return $views
}

function Write-TrackingViews {
    param([string]$Root, $Items)

    $views = Get-TrackingViews -Items $Items
    foreach ($relative in $views.Keys) {
        $path = Join-Path $Root $relative
        $dir = Split-Path -Parent $path
        if (-not (Test-Path -LiteralPath $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }
        [System.IO.File]::WriteAllText($path, $views[$relative])
    }
    # Remove generated files that no longer have a source item.
    $archiveDir = Join-Path $Root 'docs/deferred/archive'
    if (Test-Path -LiteralPath $archiveDir) {
        foreach ($file in (Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
            $relative = 'docs/deferred/archive/' + $file.Name
            if (-not $views.Contains($relative)) {
                Remove-Item -LiteralPath $file.FullName -Force
            }
        }
    }
    return $views
}

function Test-TrackingViews {
    param([string]$Root, $Items)

    $problems = [System.Collections.Generic.List[string]]::new()
    $views = Get-TrackingViews -Items $Items
    foreach ($relative in $views.Keys) {
        $path = Join-Path $Root $relative
        if (-not (Test-Path -LiteralPath $path)) {
            $problems.Add("missing generated view: $relative")
            continue
        }
        $actual = [System.IO.File]::ReadAllText($path) -replace "`r`n", "`n"
        if ($actual -cne $views[$relative]) {
            $problems.Add("stale generated view: $relative (run .\scripts\update-tracking.ps1)")
        }
    }
    $archiveDir = Join-Path $Root 'docs/deferred/archive'
    if (Test-Path -LiteralPath $archiveDir) {
        foreach ($file in (Get-ChildItem -LiteralPath $archiveDir -Filter '*.md' -File)) {
            $relative = 'docs/deferred/archive/' + $file.Name
            if (-not $views.Contains($relative)) {
                $problems.Add("unexpected generated view: $relative (run .\scripts\update-tracking.ps1)")
            }
        }
    }
    return $problems
}
