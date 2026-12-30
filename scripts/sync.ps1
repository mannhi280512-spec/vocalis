<#
.SYNOPSIS
  Đồng bộ an toàn nhánh cá nhân với origin và tích hợp thay đổi mới nhất từ main.
  Không bao giờ dùng --force, reset --hard hay clean -fd.
#>
param(
    [switch]$DryRun
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "=== VOCALIS SAFE SYNC ===" -ForegroundColor Cyan

# 1. Kiểm tra trạng thái chưa commit
$dirty = git status --porcelain
if ($dirty) {
    Write-Host "[WARN] Có thay đổi chưa commit. Hãy commit hoặc stash trước khi sync:" -ForegroundColor Yellow
    Write-Host $dirty
    exit 1
}

# 2. Xác định nhánh hiện tại
$branch = (git rev-parse --abbrev-ref HEAD).Trim()
Write-Host "Nhánh hiện tại: $branch"

# 3. Fetch từ origin
if ($DryRun) {
    Write-Host "[DRY-RUN] Sẽ chạy: git fetch origin"
    exit 0
}
git fetch origin --prune

# 4. Pull nhánh hiện tại nếu có upstream
$upstream = git rev-parse --abbrev-ref --symbolic-full-name '@{u}' 2>$null
if ($LASTEXITCODE -eq 0 -and $upstream) {
    Write-Host "Đang pull an toàn từ $upstream..."
    git pull --ff-only
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[WARN] Không thể fast-forward từ $upstream. Cần merge thủ công." -ForegroundColor Yellow
        exit 1
    }
}

# 5. Nếu đang ở nhánh dev/*, tích hợp origin/main
if ($branch -ne "main") {
    $behind = git rev-list --count "$branch..origin/main"
    if ([int]$behind -gt 0) {
        Write-Host "Nhánh $branch đang chậm hơn origin/main $behind commit. Đang merge origin/main..." -ForegroundColor Yellow
        git merge origin/main --no-edit
        if ($LASTEXITCODE -ne 0) {
            Write-Host "[CONFLICT] Có xung đột merge! Hãy giải quyết thủ công, giữ đúng chức năng cả hai phía." -ForegroundColor Red
            exit 1
        }
    } else {
        Write-Host "[OK] Nhánh $branch đã đồng bộ đầy đủ với origin/main." -ForegroundColor Green
    }
} else {
    Write-Host "[INFO] Đang ở nhánh 'main'. Khuyến nghị chuyển sang nhánh cá nhân dev/<github-username> trước khi sửa code." -ForegroundColor Yellow
}
