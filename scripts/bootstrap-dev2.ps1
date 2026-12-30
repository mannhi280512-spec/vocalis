<#
.SYNOPSIS
  Script bootstrap tự động cho lập trình viên thứ hai (hoangquy122012) sau khi clone repository Vocalis.
#>
param(
    [string]$ExpectedUser = "hoangquy122012",
    [switch]$SkipAuthCheck,
    [switch]$SkipTests
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "=== VOCALIS DEV2 BOOTSTRAP ===" -ForegroundColor Cyan

# 1. Kiểm tra công cụ bắt buộc
foreach ($tool in @("git", "gh", "rustc", "cargo")) {
    if (-not (Get-Command $tool -ErrorAction SilentlyContinue)) {
        Write-Host "[MISS] Thiếu công cụ '$tool'. Xem docs/SETUP.md để cài đặt." -ForegroundColor Yellow
        if ($tool -eq "gh" -and (Get-Command winget -ErrorAction SilentlyContinue)) {
            Write-Host "Có thể cài nhanh bằng: winget install --id GitHub.cli -e --source winget"
        }
    } else {
        Write-Host "[OK] $tool sẵn sàng." -ForegroundColor Green
    }
}

# 2. Kích hoạt Git hooks
git config core.hooksPath .githooks
Write-Host "[OK] Đã kích hoạt Git hooks (.githooks)." -ForegroundColor Green

# 3. Kiểm tra đăng nhập GitHub
if (-not $SkipAuthCheck -and (Get-Command gh -ErrorAction SilentlyContinue)) {
    gh auth status *> $null
    if ($LASTEXITCODE -ne 0) {
        Write-Host "[ACTION] Bạn chưa đăng nhập GitHub CLI. Hãy chạy: gh auth login" -ForegroundColor Yellow
        exit 1
    }
    $login = (gh api user -q .login).Trim()
    Write-Host "[OK] Đã đăng nhập GitHub với tài khoản: $login" -ForegroundColor Green
    if ($ExpectedUser -and $login -ne $ExpectedUser) {
        Write-Host "[WARN] Tài khoản hiện tại ($login) khác ExpectedUser ($ExpectedUser)." -ForegroundColor Yellow
    }
    $userBranch = "dev/$login"
} else {
    $userBranch = "dev/$ExpectedUser"
}

# 4. Cấu hình Git identity cục bộ (an toàn, không lộ thông tin cá nhân)
$curName = git config user.name 2>$null
if (-not $curName) {
    git config user.name $ExpectedUser
    git config user.email "$ExpectedUser@users.noreply.github.com"
    Write-Host "[OK] Đã cấu hình git user.name/user.email cục bộ." -ForegroundColor Green
}

# 5. Fetch và chuyển sang nhánh cá nhân
git fetch origin --prune
$localExists = git branch --list $userBranch
$remoteExists = git ls-remote --heads origin $userBranch

if ($localExists) {
    git checkout $userBranch
} elseif ($remoteExists) {
    git checkout -b $userBranch --track "origin/$userBranch"
} else {
    git checkout -b $userBranch origin/main
    Write-Host "[INFO] Đã tạo nhánh mới $userBranch từ origin/main." -ForegroundColor Cyan
}
Write-Host "[OK] Đang làm việc trên nhánh: $userBranch" -ForegroundColor Green

# 6. Chạy doctor & kiểm tra đồng bộ phiên bản
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/doctor.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/release-verify.ps1

# 7. Kiểm tra test nhẹ (tùy chọn)
if (-not $SkipTests -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Đang chạy unit test lõi (core-common, core-nlu, ui-settings)..." -ForegroundColor Cyan
    cargo test -p core-common -p core-nlu --lib
    cargo test -p ui-settings --bin vocalis-settings
}

Write-Host "`n[HOÀN TẤT] Máy phát triển đã sẵn sàng! Mở C:\dev\vocalis trong Google Antigravity để bắt đầu." -ForegroundColor Green
