<#
.SYNOPSIS
  Tính toán phiên bản SemVer 2.0.0 tiếp theo từ các file .changes/*.md chưa phát hành.
#>
param(
    [switch]$Json,
    [string]$ChangesDir = ".changes",
    [string]$CurrentVersionOverride = ""
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

function Get-CurrentVersion {
    if ($CurrentVersionOverride) { return $CurrentVersionOverride.Trim() }
    $cargo = Get-Content "Cargo.toml" -Raw
    if ($cargo -match '\[workspace\.package\][\s\S]*?version\s*=\s*"(\d+\.\d+\.\d+)"') {
        return $Matches[1]
    }
    if (Test-Path "VERSION") {
        return (Get-Content "VERSION" -Raw).Trim()
    }
    return "0.1.0"
}

function Bump-SemVer([string]$ver, [string]$bump) {
    $parts = $ver.Split('.')
    [int]$maj = $parts[0]; [int]$min = $parts[1]; [int]$pat = $parts[2]
    switch ($bump) {
        "major" { return "$($maj + 1).0.0" }
        "minor" { return "$maj.$($min + 1).0" }
        "patch" { return "$maj.$min.$($pat + 1)" }
        default { return $ver }
    }
}

$rank = @{ "none" = 0; "patch" = 1; "minor" = 2; "major" = 3 }
$highest = "none"
$items = @()

if (Test-Path $ChangesDir) {
    $files = Get-ChildItem -Path $ChangesDir -Filter "*.md" | Where-Object { $_.Name -ne "README.md" } | Sort-Object Name
    foreach ($f in $files) {
        $raw = Get-Content $f.FullName -Raw -Encoding UTF8
        $type = ""; $bump = "none"; $title = ""; $scope = ""
        if ($raw -match '(?m)^type:\s*(.+)$') { $type = $Matches[1].Trim().ToLower() }
        if ($raw -match '(?m)^bump:\s*(.+)$') { $bump = $Matches[1].Trim().ToLower() }
        if ($raw -match '(?m)^title:\s*(.+)$') { $title = $Matches[1].Trim() }
        if ($raw -match '(?m)^scope:\s*(.+)$') { $scope = $Matches[1].Trim() }
        if (-not $rank.ContainsKey($bump)) { $bump = "none" }
        if ($rank[$bump] -gt $rank[$highest]) { $highest = $bump }
        $items += [PSCustomObject]@{
            file  = $f.Name
            type  = $type
            bump  = $bump
            scope = $scope
            title = $title
        }
    }
}

$current = Get-CurrentVersion
$next = Bump-SemVer $current $highest

$result = [PSCustomObject]@{
    current      = $current
    next         = $next
    bump         = $highest
    changesCount = $items.Count
    changes      = $items
}

if ($Json) {
    $result | ConvertTo-Json -Depth 5
} else {
    Write-Host "Phiên bản hiện tại : v$current"
    Write-Host "Mức tăng đề xuất   : $highest"
    Write-Host "Phiên bản tiếp theo: v$next"
    Write-Host "Số ghi chú chờ     : $($items.Count)"
    foreach ($it in $items) {
        Write-Host "  - [$($it.type)/$($it.bump)] $($it.title) ($($it.file))"
    }
}
