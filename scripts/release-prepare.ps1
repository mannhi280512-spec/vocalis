<#
.SYNOPSIS
  Tổng hợp ghi chú từ .changes/ vào CHANGELOG.md, cập nhật update-manifest.json,
  đồng bộ phiên bản vào Cargo.toml, VERSION và installer/vocalis.iss.
#>
param(
    [switch]$DryRun,
    [string]$ChangesDir = ".changes",
    [string]$ReleaseUrl = ""
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

$preview = & (Join-Path $PSScriptRoot "version-preview.ps1") -Json -ChangesDir $ChangesDir | ConvertFrom-Json
if ($preview.bump -eq "none" -or $preview.changesCount -eq 0) {
    Write-Host "[INFO] Không có thay đổi nào cần phát hành (bump=none)." -ForegroundColor Yellow
    exit 0
}

$newVer = $preview.next
$tag = "v$newVer"

# Chống phát hành trùng
$existingTag = git tag -l $tag
if ($existingTag) {
    Write-Host "[ERROR] Tag $tag đã tồn tại! Dừng để tránh phát hành trùng." -ForegroundColor Red
    exit 1
}

# Ngày theo múi giờ Việt Nam (UTC+7)
$vnTime = [System.TimeZoneInfo]::ConvertTimeBySystemTimeZoneId([DateTime]::UtcNow, "SE Asia Standard Time")
$dateDisplay = $vnTime.ToString("dd/MM/yyyy")
$dateIso = $vnTime.ToString("yyyy-MM-dd")

$features = @()
$improvements = @()
$fixes = @()
$security = @()
$notes = @()

$files = Get-ChildItem -Path $ChangesDir -Filter "*.md" | Where-Object { $_.Name -ne "README.md" } | Sort-Object Name
foreach ($f in $files) {
    $raw = Get-Content $f.FullName -Raw -Encoding UTF8
    $type = "chore"; $title = $f.BaseName; $desc = ""
    if ($raw -match '(?m)^type:\s*(.+)$') { $type = $Matches[1].Trim().ToLower() }
    if ($raw -match '(?m)^title:\s*(.+)$') { $title = $Matches[1].Trim() }
    if ($raw -match '(?s)^---\r?\n.*?\r?\n---\r?\n(.+)$') {
        $body = $Matches[1].Trim()
        if ($body -match '(?s)^(.+?)(?:\r?\n## Lưu ý người dùng\r?\n(.+?))?(?:\r?\n## Tương thích\r?\n(.+?))?$') {
            $desc = $Matches[1].Trim()
            if ($Matches[2]) { $notes += $Matches[2].Trim() }
        }
    }
    $entry = if ($desc -and $desc -ne $title) { "$title — $desc" } else { $title }
    switch ($type) {
        "feat"     { $features += $entry }
        "fix"      { $fixes += $entry }
        "perf"     { $improvements += $entry }
        "refactor" { $improvements += $entry }
        "security" { $security += $entry }
        default    { }
    }
}

$sb = New-Object System.Text.StringBuilder
[void]$sb.AppendLine("## 🚀 $tag — $dateDisplay")
[void]$sb.AppendLine()
if ($features.Count -gt 0) {
    [void]$sb.AppendLine("### ✨ Tính năng mới")
    foreach ($x in $features) { [void]$sb.AppendLine("- $x") }
    [void]$sb.AppendLine()
}
if ($improvements.Count -gt 0) {
    [void]$sb.AppendLine("### 🛠️ Cải tiến")
    foreach ($x in $improvements) { [void]$sb.AppendLine("- $x") }
    [void]$sb.AppendLine()
}
if ($fixes.Count -gt 0) {
    [void]$sb.AppendLine("### 🐛 Khắc phục lỗi")
    foreach ($x in $fixes) { [void]$sb.AppendLine("- $x") }
    [void]$sb.AppendLine()
}
if ($security.Count -gt 0) {
    [void]$sb.AppendLine("### 🔒 Bảo mật")
    foreach ($x in $security) { [void]$sb.AppendLine("- $x") }
    [void]$sb.AppendLine()
}
if ($notes.Count -gt 0) {
    [void]$sb.AppendLine("### ⚠️ Lưu ý quan trọng")
    foreach ($x in $notes) { [void]$sb.AppendLine("- $x") }
    [void]$sb.AppendLine()
}
$newSection = $sb.ToString().TrimEnd()

if ($DryRun) {
    Write-Host "=== DRY-RUN RELEASE: $tag ($dateIso) ===" -ForegroundColor Cyan
    Write-Host $newSection
    Write-Host "`n[DRY-RUN] Không thay đổi bất kỳ file nào." -ForegroundColor Green
    exit 0
}

$utf8NoBom = New-Object System.Text.UTF8Encoding($false)

# 1. Cập nhật Cargo.toml ([workspace.package].version)
$cargo = Get-Content "Cargo.toml" -Raw -Encoding UTF8
$cargoUpdated = [regex]::Replace($cargo, '(\[workspace\.package\][\s\S]*?version\s*=\s*")(\d+\.\d+\.\d+)(")', "`${1}$newVer`${3}", 1)
[System.IO.File]::WriteAllText((Join-Path $repoRoot "Cargo.toml"), $cargoUpdated, $utf8NoBom)

# 2. Cập nhật VERSION
[System.IO.File]::WriteAllText((Join-Path $repoRoot "VERSION"), "$newVer`n", $utf8NoBom)

# 3. Cập nhật installer/vocalis.iss (#define AppVersion)
if (Test-Path "installer/vocalis.iss") {
    $iss = Get-Content "installer/vocalis.iss" -Raw -Encoding UTF8
    $issUpdated = [regex]::Replace($iss, '(#define\s+AppVersion\s+")(\d+\.\d+\.\d+)(")', "`${1}$newVer`${3}", 1)
    [System.IO.File]::WriteAllText((Join-Path $repoRoot "installer/vocalis.iss"), $issUpdated, $utf8NoBom)
}

# 4. Cập nhật CHANGELOG.md
$changelogPath = Join-Path $repoRoot "CHANGELOG.md"
$existing = Get-Content $changelogPath -Raw -Encoding UTF8
if ($existing -match '(?m)^## 🚀') {
    $idx = $existing.IndexOf("## 🚀")
    $updatedChangelog = $existing.Substring(0, $idx) + $newSection + "`n`n" + $existing.Substring($idx)
} else {
    $updatedChangelog = $existing.TrimEnd() + "`n`n" + $newSection + "`n"
}
[System.IO.File]::WriteAllText($changelogPath, $updatedChangelog, $utf8NoBom)

# 5. Cập nhật update-manifest.json
$manifest = [ordered]@{
    version        = $newVer
    releaseDate    = $dateIso
    title          = "Đã có bản cập nhật mới $tag"
    features       = @($features)
    improvements   = @($improvements)
    fixes          = @($fixes)
    importantNotes = @($notes)
    releaseUrl     = $ReleaseUrl
}
$manifestJson = $manifest | ConvertTo-Json -Depth 5
[System.IO.File]::WriteAllText((Join-Path $repoRoot "update-manifest.json"), $manifestJson + "`n", $utf8NoBom)

# 6. Di chuyển file đã xử lý sang .changes/archive/
$archiveDir = Join-Path $ChangesDir "archive"
if (-not (Test-Path $archiveDir)) { New-Item -ItemType Directory -Path $archiveDir -Force | Out-Null }
foreach ($f in $files) {
    Move-Item -Path $f.FullName -Destination (Join-Path $archiveDir $f.Name) -Force
}

Write-Host "[OK] Đã chuẩn bị phát hành $tag (Cargo.toml, VERSION, vocalis.iss, CHANGELOG.md, update-manifest.json)." -ForegroundColor Green
