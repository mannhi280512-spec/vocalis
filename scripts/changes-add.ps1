<#
.SYNOPSIS
  Tạo file ghi chú thay đổi duy nhất trong .changes/ để tránh xung đột giữa 2 lập trình viên.
#>
param(
    [Parameter(Mandatory=$true)]
    [ValidateSet("feat","fix","perf","refactor","style","docs","test","build","ci","chore","revert","security")]
    [string]$Type,

    [Parameter(Mandatory=$true)]
    [ValidateSet("none","patch","minor","major")]
    [string]$Bump,

    [Parameter(Mandatory=$true)]
    [string]$Title,

    [string]$Description = "",
    [string]$Scope = "app",
    [string]$Note = "",
    [string]$Compatibility = "",
    [string]$Author = ""
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

if (-not $Author) {
    if (Get-Command gh -ErrorAction SilentlyContinue) {
        $ghUser = gh api user -q .login 2>$null
        if ($LASTEXITCODE -eq 0 -and $ghUser) { $Author = $ghUser.Trim() }
    }
    if (-not $Author) {
        $Author = ((git config user.name 2>$null) -replace '[^a-zA-Z0-9_-]', '-').ToLower()
    }
    if (-not $Author) { $Author = "dev" }
}

$date = Get-Date -Format "yyyyMMdd"
$slug = ($Title.ToLower() -replace '[^a-z0-9]+', '-' -replace '^-|-$', '')
if (-not $slug) { $slug = "change" }
if ($slug.Length -gt 32) { $slug = $slug.Substring(0, 32).TrimEnd('-') }
$uid = [guid]::NewGuid().ToString("N").Substring(0, 6)

$dir = Join-Path $repoRoot ".changes"
if (-not (Test-Path $dir)) { New-Item -ItemType Directory -Path $dir -Force | Out-Null }

$fileName = "$date-$Author-$slug-$uid.md"
$filePath = Join-Path $dir $fileName

if (-not $Description) { $Description = $Title }

$content = @"
---
type: $Type
bump: $Bump
scope: $Scope
author: $Author
date: $(Get-Date -Format "yyyy-MM-dd")
title: $Title
---

$Description
"@

if ($Note) {
    $content += "`n`n## Lưu ý người dùng`n$Note`n"
}
if ($Compatibility) {
    $content += "`n`n## Tương thích`n$Compatibility`n"
}

[System.IO.File]::WriteAllText($filePath, $content.Trim() + "`n", (New-Object System.Text.UTF8Encoding($false)))
Write-Host "[OK] Đã tạo ghi chú thay đổi: .changes/$fileName" -ForegroundColor Green
