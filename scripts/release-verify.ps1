<#
.SYNOPSIS
  Xác minh tính nhất quán phiên bản giữa Cargo.toml, VERSION, installer/vocalis.iss và update-manifest.json.
#>
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

$cargo = Get-Content "Cargo.toml" -Raw -Encoding UTF8
if ($cargo -notmatch '\[workspace\.package\][\s\S]*?version\s*=\s*"(\d+\.\d+\.\d+)"') {
    Write-Host "[FAIL] Không đọc được [workspace.package].version trong Cargo.toml" -ForegroundColor Red
    exit 1
}
$vCargo = $Matches[1]

$vFile = (Get-Content "VERSION" -Raw -Encoding UTF8).Trim()
$manifest = Get-Content "update-manifest.json" -Raw -Encoding UTF8 | ConvertFrom-Json
$vManifest = $manifest.version

$vIss = ""
if (Test-Path "installer/vocalis.iss") {
    $iss = Get-Content "installer/vocalis.iss" -Raw -Encoding UTF8
    if ($iss -match '#define\s+AppVersion\s+"(\d+\.\d+\.\d+)"') { $vIss = $Matches[1] }
}

$ok = $true
Write-Host "Cargo.toml           : $vCargo"
Write-Host "VERSION              : $vFile"
Write-Host "update-manifest.json : $vManifest"
Write-Host "installer/vocalis.iss: $vIss"

if ($vFile -ne $vCargo) { Write-Host "[FAIL] VERSION không khớp Cargo.toml" -ForegroundColor Red; $ok = $false }
if ($vManifest -ne $vCargo) { Write-Host "[FAIL] update-manifest.json không khớp Cargo.toml" -ForegroundColor Red; $ok = $false }
if ($vIss -and $vIss -ne $vCargo) { Write-Host "[FAIL] installer/vocalis.iss không khớp Cargo.toml" -ForegroundColor Red; $ok = $false }

if (-not (Test-Path "CHANGELOG.md")) {
    Write-Host "[FAIL] Thiếu CHANGELOG.md" -ForegroundColor Red; $ok = $false
} else {
    $cl = Get-Content "CHANGELOG.md" -Raw -Encoding UTF8
    if ($cl -notmatch [regex]::Escape("v$vCargo")) {
        Write-Host "[FAIL] CHANGELOG.md chưa có mục cho v$vCargo" -ForegroundColor Red; $ok = $false
    }
}

if (-not $ok) { exit 1 }
Write-Host "[OK] Metadata phiên bản đồng bộ hoàn toàn (v$vCargo)." -ForegroundColor Green
exit 0
