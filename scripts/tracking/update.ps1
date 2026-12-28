# Regenerate the tracking views from the canonical item store.
# Dot-sourced by `scripts/update-tracking.ps1`; defines functions only.

function Invoke-TrackingUpdate {
    param([string]$Root)

    $items = @(Get-TrackingItems -Root $Root)
    $views = Write-TrackingViews -Root $Root -Items $items
    Write-Host ("tracking: wrote {0} view(s) from {1} item(s)" -f $views.Count, $items.Count)
}
