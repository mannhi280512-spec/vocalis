<#
.SYNOPSIS
  Kiểm tra sức khỏe môi trường phát triển Vocalis (Rust, Git, GitHub CLI, hooks, cấu hình).
#>
$ErrorActionPreference = "Continue"
$repoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $repoRoot

Write-Host "=== VOCALIS DOCTOR ===" -ForegroundColor Cyan
$issues = 0

function Check-Tool($name, $argsList) {
    $cmd = Get-Command $name -ErrorAction SilentlyContinue
    if ($cmd) {
        $ver = & $name @argsList 2>&1 | Select-Object -First 1
        Write-Host "[OK] $name : $ver" -ForegroundColor Green
    } else {
        Write-Host "[MISS] $name : chưa được cài đặt" -ForegroundColor Yellow
        $script:issues++
    }
}

Check-Tool "git" @("--version")
Check-Tool "gh" @("--version")
Check-Tool "rustc" @("--version")
Check-Tool "cargo" @("--version")
Check-Tool "rustfmt" @("--version")

Write-Host "`n--- Git Repository ---" -ForegroundColor Cyan
$branch = git rev-parse --abbrev-ref HEAD 2>$null
$remote = git remote get-url origin 2>$null
$hooksPath = git config core.hooksPath 2>$null
Write-Host "Nhánh hiện tại : $branch"
Write-Host "Remote origin  : $remote"
Write-Host "Hooks path     : $(if ($hooksPath) { $hooksPath } else { '(chưa kích hoạt - chạy: git config core.hooksPath .githooks)' })"

Write-Host "`n--- GitHub Auth ---" -ForegroundColor Cyan
if (Get-Command gh -ErrorAction SilentlyContinue) {
    $auth = gh auth status 2>&1
    if ($LASTEXITCODE -eq 0) {
        Write-Host "[OK] gh đã đăng nhập" -ForegroundColor Green
    } else {
        Write-Host "[WARN] gh chưa đăng nhập. Chạy: gh auth login" -ForegroundColor Yellow
        $issues++
    }
}

Write-Host "`n--- Phiên bản dự án ---" -ForegroundColor Cyan
if (Test-Path "Cargo.toml") {
    $cargoToml = Get-Content "Cargo.toml" -Raw
    if ($cargoToml -match '\[workspace\.package\][\s\S]*?version\s*=\s*"([^"]+)"') {
        Write-Host "Cargo.toml workspace version : $($Matches[1])"
    }
}
if (Test-Path "VERSION") {
    Write-Host "VERSION file                 : $((Get-Content 'VERSION' -Raw).Trim())"
}

Write-Host "`n--- Antigravity Rules ---" -ForegroundColor Cyan
foreach ($rf in @("AGENTS.md", ".agents/rules/development.md", ".agents/rules/github-sync.md", ".agents/rules/versioning.md", ".agents/rules/security.md", ".agents/rules/release.md")) {
    if (Test-Path $rf) { Write-Host "[OK] $rf" -ForegroundColor Green } else { Write-Host "[MISS] $rf" -ForegroundColor Red; $issues++ }
}

Write-Host "`nKết quả doctor: $(if ($issues -eq 0) { 'SẴN SÀNG' } else { "$issues mục cần lưu ý" })" -ForegroundColor $(if ($issues -eq 0) { 'Green' } else { 'Yellow' })
exit 0
