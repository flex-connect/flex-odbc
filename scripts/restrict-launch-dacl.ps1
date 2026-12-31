# Pin the launch-path DACLs (ADR 0042): the launch-path check accepts write
# access only for the current user, Administrators, and SYSTEM. A
# cache-restored or downloaded file can inherit a broader DACL from the runner
# workspace, so pin each launch executable and the launch directory chain to
# exactly the accepted principals.
param(
    [string[]]$Executable = @()
)

$ErrorActionPreference = 'Stop'

$full = [System.Security.AccessControl.FileSystemRights]::FullControl
$allow = [System.Security.AccessControl.AccessControlType]::Allow
$inherit = [System.Security.AccessControl.InheritanceFlags]::ContainerInherit -bor [System.Security.AccessControl.InheritanceFlags]::ObjectInherit
$propagate = [System.Security.AccessControl.PropagationFlags]::None
$current = [System.Security.Principal.WindowsIdentity]::GetCurrent().User
$system = [System.Security.Principal.SecurityIdentifier]::new('S-1-5-18')
$admins = [System.Security.Principal.SecurityIdentifier]::new('S-1-5-32-544')

foreach ($path in $Executable) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) {
        throw "launch executable not found: $path"
    }
    $acl = Get-Acl -LiteralPath $path
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.Access)) {
        [void]$acl.RemoveAccessRule($rule)
    }
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($current, $full, $allow))
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($system, $full, $allow))
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($admins, $full, $allow))
    Set-Acl -LiteralPath $path -AclObject $acl
}

# The launch-path check walks the executable's immediate parent and every
# ancestor up to the volume root. Pin the workspace, target\debug, the temp
# tree when it is on the same volume, and every ancestor to the root. The ACEs
# are inheritable so files and directories created after this step (cargo
# outputs, tempdirs) inherit the accepted principals instead of an empty DACL.
$workspace = (Get-Location).Path
$volumeRoot = [System.IO.Path]::GetPathRoot($workspace)
$directories = [System.Collections.Generic.List[string]]::new()

function Add-DirectoryChain([string]$start) {
    $cursor = $start
    while ($cursor) {
        if (-not $directories.Contains($cursor)) { [void]$directories.Add($cursor) }
        $parent = Split-Path -Parent $cursor
        if (-not $parent -or $parent -eq $cursor) { break }
        $cursor = $parent
    }
}

Add-DirectoryChain $workspace
Add-DirectoryChain (Join-Path $workspace "target\debug")
if ($env:TEMP -and $env:TEMP.StartsWith($volumeRoot, [System.StringComparison]::OrdinalIgnoreCase)) {
    Add-DirectoryChain $env:TEMP
}

foreach ($path in $directories) {
    if (-not (Test-Path -LiteralPath $path -PathType Container)) { continue }
    $acl = Get-Acl -LiteralPath $path
    $acl.SetAccessRuleProtection($true, $false)
    foreach ($rule in @($acl.Access)) {
        [void]$acl.RemoveAccessRule($rule)
    }
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($current, $full, $inherit, $propagate, $allow))
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($system, $full, $inherit, $propagate, $allow))
    $acl.AddAccessRule([System.Security.AccessControl.FileSystemAccessRule]::new($admins, $full, $inherit, $propagate, $allow))
    try {
        Set-Acl -LiteralPath $path -AclObject $acl
    } catch {
        if ($path -eq $volumeRoot) {
            Write-Host "skipping volume root $path`: $($_.Exception.Message)"
        } else {
            throw
        }
    }
}
