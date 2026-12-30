<#
.SYNOPSIS
  Hỗ trợ khôi phục an toàn (rollback) bằng git revert, không xóa lịch sử Git.
#>
param(
    [Parameter(Mandatory=$true)]
    [string]$Target,
    [switch]$DryRun
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "=== VOCALIS SAFE ROLLBACK ===" -ForegroundColor Cyan
$resolved = git rev-parse --verify "$Target^{commit}" 2>$null
if ($LASTEXITCODE -ne 0) {
    Write-Host "[FAIL] Không tìm thấy commit/tag: $Target" -ForegroundColor Red
    exit 1
}

$short = git rev-parse --short $resolved
$subject = git log -1 --format=%s $resolved
Write-Host "Mục tiêu rollback: $Target ($short — $subject)"

if ($DryRun) {
    Write-Host "[DRY-RUN] Sẽ tạo nhánh revert/rollback-$short từ HEAD và chạy: git revert --no-edit $short" -ForegroundColor Green
    exit 0
}

$branch = "revert/rollback-$short"
git checkout -b $branch
git revert --no-edit $resolved
if ($LASTEXITCODE -ne 0) {
    Write-Host "[WARN] Có xung đột khi revert. Hãy giải quyết thủ công hoặc chạy: git revert --abort" -ForegroundColor Yellow
    exit 1
}
Write-Host "[OK] Đã tạo commit revert an toàn trên nhánh $branch. Hãy chạy verify và tạo PR vào main." -ForegroundColor Green
