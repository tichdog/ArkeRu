# Build a local branch on top of the original repository, weekly or whenever it is run.
#
#   pwsh tools/sync-upstream.ps1 -DryRun
#   pwsh tools/sync-upstream.ps1
#   pwsh tools/sync-upstream.ps1 -Push
#
# The newest `integ/<major>.<minor>` branch is used unless -Branch is given. The script keeps a
# `sync-backup/<timestamp>` branch, stops on conflicts with instructions, and only pushes when
# -Push is passed (a rebase is pushed with --force-with-lease).

[CmdletBinding()]
param(
    [string]$Upstream = "origin",
    [string]$Branch,
    [ValidateSet("rebase", "merge")]
    [string]$Mode = "rebase",
    [string]$PushRemote = "fork",
    [switch]$Push,
    [switch]$DryRun
)

$ErrorActionPreference = "Stop"

function Invoke-Git {
    & git @args
    if ($LASTEXITCODE -ne 0) {
        throw "git $($args -join ' ') failed"
    }
}

$root = (& git rev-parse --show-toplevel).Trim()
Set-Location $root

$dirty = @(& git status --porcelain)
if ($dirty.Count -gt 0) {
    throw "the working tree is not clean; commit or stash the changes first:`n$($dirty -join "`n")"
}

Write-Host "fetching $Upstream..."
Invoke-Git fetch $Upstream --prune

if (-not $Branch) {
    $integ = & git for-each-ref --format='%(refname:short)' "refs/remotes/$Upstream/integ/*" |
        ForEach-Object { $_.Substring($Upstream.Length + 1) } |
        Where-Object { $_ -match '^integ/\d+\.\d+$' } |
        Sort-Object { [version]($_ -replace '^integ/', '') } -Descending |
        Select-Object -First 1
    if ($integ) {
        $Branch = $integ
    } else {
        $head = & git symbolic-ref --quiet --short "refs/remotes/$Upstream/HEAD" 2>$null
        $Branch = if ($head) { $head.Substring($Upstream.Length + 1) } else { "main" }
    }
}

$target = "$Upstream/$Branch"
& git rev-parse --verify --quiet $target | Out-Null
if ($LASTEXITCODE -ne 0) {
    throw "$target does not exist; pass -Branch with the branch to sync from"
}

$behind = [int]((& git rev-list --count "HEAD..$target").Trim())
if ($behind -eq 0) {
    Write-Host "already up to date with $target"
    exit 0
}

Write-Host "$behind commit(s) in $target are not in HEAD"
if ($DryRun) {
    Write-Host "would $Mode HEAD onto $target"
    & git log --oneline "HEAD..$target"
    exit 0
}

$backup = "sync-backup/" + (Get-Date -Format "yyyyMMdd-HHmmss")
Invoke-Git branch $backup HEAD
Write-Host "backup: $backup"

if ($Mode -eq "rebase") {
    & git rebase --rebase-merges $target
    if ($LASTEXITCODE -ne 0) {
        Write-Host ""
        Write-Host "conflicts stopped the rebase. Resolve them, then run:" -ForegroundColor Yellow
        Write-Host "  git add -A; git rebase --continue"
        Write-Host "or go back with:"
        Write-Host "  git rebase --abort"
        Write-Host "the branch from before this run is $backup"
        & git status --short
        exit 1
    }
} else {
    & git merge --no-ff --no-edit $target
    if ($LASTEXITCODE -ne 0) {
        Write-Host ""
        Write-Host "conflicts stopped the merge. Resolve them, then run:" -ForegroundColor Yellow
        Write-Host "  git add -A; git commit"
        Write-Host "or go back with:"
        Write-Host "  git merge --abort"
        Write-Host "the branch from before this run is $backup"
        & git status --short
        exit 1
    }
}

if ($Push) {
    $current = (& git branch --show-current).Trim()
    if (-not $current) {
        throw "cannot push from a detached HEAD"
    }
    if ($Mode -eq "rebase") {
        Invoke-Git push --force-with-lease $PushRemote "HEAD:$current"
    } else {
        Invoke-Git push $PushRemote "HEAD:$current"
    }
    Write-Host "pushed $current to $PushRemote"
}

Write-Host "done: HEAD is on $target; the previous tip is $backup"
