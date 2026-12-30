<#
.SYNOPSIS
  Kiểm tra bảo mật, file lớn, ghi chú .changes/, và (tùy chọn) lint/test/build.
#>
param(
    [ValidateSet("pre-commit", "pre-push", "full")]
    [string]$Mode = "full"
)
$ErrorActionPreference = "Stop"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "=== VOCALIS VERIFY ($Mode) ===" -ForegroundColor Cyan

# 1. Xác định danh sách file cần quét
if ($Mode -eq "pre-commit") {
    $files = git diff --cached --name-only --diff-filter=ACM
} else {
    $files = git ls-files
}

# 2. Quét secret
$secretPattern = '(?i)(ghp_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AKIA[0-9A-Z]{16}|sk-[A-Za-z0-9]{20,}|-----BEGIN [A-Z ]*PRIVATE KEY-----|AIza[0-9A-Za-z\-_]{35}|xox[baprs]-[0-9A-Za-z\-]{10,})'
$blockedNames = '(?i)(^\.env$|\.env\.|\.pem$|\.key$|\.pfx$|\.p12$|\.local\.wav$)'
$errors = @()

foreach ($f in $files) {
    if (-not $f -or -not (Test-Path $f -PathType Leaf)) { continue }
    $leaf = Split-Path $f -Leaf
    if ($leaf -ne ".env.example" -and $leaf -match $blockedNames) {
        $errors += "[BLOCKED FILE] Không được commit file nhạy cảm: $f"
    }
    $sz = (Get-Item $f).Length
    if ($sz -gt 5242880) {
        $errors += "[LARGE FILE] File vượt quá 5 MB ($([math]::Round($sz/1MB,2)) MB): $f"
    }
    $m = Select-String -Path $f -Pattern $secretPattern -ErrorAction SilentlyContinue
    if ($m) {
        $lines = ($m | ForEach-Object { $_.LineNumber }) -join ','
        $errors += "[SECRET PATTERN] Phát hiện mẫu bí mật tại $f (dòng: $lines)"
    }
}

if ($errors.Count -gt 0) {
    foreach ($e in $errors) { Write-Host $e -ForegroundColor Red }
    exit 1
}
Write-Host "[OK] Quét bảo mật & kích thước file sạch ($($files.Count) file)." -ForegroundColor Green

# 3. Kiểm tra định dạng .changes/
$changeFiles = Get-ChildItem -Path ".changes" -Filter "*.md" -ErrorAction SilentlyContinue | Where-Object { $_.Name -ne "README.md" }
foreach ($cf in $changeFiles) {
    $txt = Get-Content $cf.FullName -Raw
    foreach ($k in @("type:", "bump:", "title:")) {
        if ($txt -notmatch [regex]::Escape($k)) {
            Write-Host "[FAIL] $($cf.Name) thiếu trường bắt buộc '$k'" -ForegroundColor Red
            exit 1
        }
    }
}
Write-Host "[OK] Đã kiểm tra $($changeFiles.Count) file ghi chú trong .changes/." -ForegroundColor Green

# 4. Kiểm tra Rust (chỉ ở chế độ full)
if ($Mode -eq "full") {
    Write-Host "Đang chạy cargo fmt --check..." -ForegroundColor Cyan
    cargo fmt --all -- --check
    if ($LASTEXITCODE -ne 0) { exit 1 }

    Write-Host "Đang chạy cargo test --workspace --lib..." -ForegroundColor Cyan
    cargo test --workspace --lib
    if ($LASTEXITCODE -ne 0) { exit 1 }

    Write-Host "[OK] Tất cả kiểm tra full đều PASS." -ForegroundColor Green
}
exit 0
