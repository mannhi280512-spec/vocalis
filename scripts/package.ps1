<#
.SYNOPSIS
    Build bản release tối ưu (opt-level = 3, lto = "fat") và đóng gói VocalisSetup.exe bằng Inno Setup 6.
.PARAMETER FullOffline
    Đóng gói thêm model Whisper `ggml-small-q5_1.bin` để tạo `VocalisSetup-FullOffline.exe`.
.PARAMETER UiAccess
    Build biến thể manifest `uiAccess="true"` (cần ký số bằng signtool.exe trước khi phân phối — xem docs/UIACCESS.md).
.PARAMETER Admin
    Build biến thể manifest `requireAdministrator` (Run as Administrator — điều khiển cửa sổ Admin không cần chứng chỉ ký số).
.PARAMETER SkipBuild
    Bỏ qua `cargo build --release` nếu đã build sẵn binary trong `target\release`.
.PARAMETER IsccPath
    Đường dẫn tới `ISCC.exe` của Inno Setup 6.
#>
[CmdletBinding()]
param(
    [switch]$FullOffline,
    [switch]$UiAccess,
    [switch]$Admin,
    [switch]$SkipBuild,
    [string]$IsccPath = "C:\Users\LONG\AppData\Local\Programs\Inno Setup 6\ISCC.exe"
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

# Nạp lại PATH để tìm được cargo/cmake trên phiên PowerShell sạch.
$env:Path = [Environment]::GetEnvironmentVariable("Path", "Machine") + ";" + [Environment]::GetEnvironmentVariable("Path", "User")

# 1. Tìm ISCC.exe
if (-not (Test-Path $IsccPath)) {
    $candidates = @(
        (Get-Command ISCC.exe -ErrorAction SilentlyContinue | Select-Object -ExpandProperty Source),
        "${env:LOCALAPPDATA}\Programs\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
        "${env:ProgramFiles}\Inno Setup 6\ISCC.exe"
    ) | Where-Object { $_ -and (Test-Path $_) }
    if ($candidates.Count -gt 0) {
        $IsccPath = $candidates[0]
    } else {
        throw "Không tìm thấy Inno Setup 6 (ISCC.exe). Hãy truyền -IsccPath."
    }
}
Write-Host "Using Inno Setup Compiler: $IsccPath"

# 2. Build release tối ưu
if (-not $SkipBuild) {
    Remove-Item Env:VOCALIS_UIACCESS -ErrorAction SilentlyContinue
    Remove-Item Env:VOCALIS_ADMIN -ErrorAction SilentlyContinue
    if ($UiAccess) {
        Write-Host "Building release with VOCALIS_UIACCESS=1 (uiAccess=true manifest)..."
        $env:VOCALIS_UIACCESS = "1"
    } elseif ($Admin) {
        Write-Host "Building release with VOCALIS_ADMIN=1 (requireAdministrator manifest)..."
        $env:VOCALIS_ADMIN = "1"
    } else {
        Write-Host "Building release (opt-level = 3, lto = fat, codegen-units = 1)..."
    }
    # Khắc phục bug cmake-rs 0.1.58 trên Visual Studio generator lọc bỏ /O2 khỏi CMAKE_*_FLAGS_RELEASE.
    $prevToolchain = $env:CMAKE_TOOLCHAIN_FILE
    $env:CMAKE_TOOLCHAIN_FILE = Join-Path $RepoRoot "scripts\whisper-msvc-opt.cmake"
    cargo build --release --workspace --bins
    $rc = $LASTEXITCODE
    if ($null -eq $prevToolchain) { Remove-Item Env:CMAKE_TOOLCHAIN_FILE -ErrorAction SilentlyContinue } else { $env:CMAKE_TOOLCHAIN_FILE = $prevToolchain }
    Remove-Item Env:VOCALIS_UIACCESS -ErrorAction SilentlyContinue
    Remove-Item Env:VOCALIS_ADMIN -ErrorAction SilentlyContinue
    if ($rc -ne 0) {
        throw "cargo build --release thất bại (exit code $rc)"
    }
}

# 3. Chuẩn bị thư mục staging sạch
$DistDir = Join-Path $RepoRoot "dist"
$StagingDir = Join-Path $DistDir "staging"
if (Test-Path $StagingDir) {
    Remove-Item -Recurse -Force $StagingDir
}
New-Item -ItemType Directory -Force -Path $StagingDir | Out-Null

$ReleaseDir = Join-Path $RepoRoot "target\release"
$VoskDllDir = Join-Path $RepoRoot "third_party\vosk"
$RequiredBins = @("vocalis.exe", "vocalis-settings.exe")
$RequiredDlls = @("libvosk.dll", "libgcc_s_seh-1.dll", "libstdc++-6.dll", "libwinpthread-1.dll")

foreach ($bin in $RequiredBins) {
    $src = Join-Path $ReleaseDir $bin
    if (-not (Test-Path $src)) {
        throw "Thiếu binary release: $src"
    }
    Copy-Item -Force $src (Join-Path $StagingDir $bin)
}

foreach ($dll in $RequiredDlls) {
    $src = Join-Path $VoskDllDir $dll
    if (-not (Test-Path $src)) {
        throw "Thiếu Vosk runtime DLL: $src (hãy chạy scripts\fetch-deps.ps1 trước)"
    }
    Copy-Item -Force $src (Join-Path $StagingDir $dll)
}

# 4. Copy 2 model Vosk small (đóng gói sẵn để chạy 100% offline ngay lập tức — ADR-07)
$VoskModels = @("vosk-model-small-vn-0.4", "vosk-model-small-en-us-0.15")
$StageVoskDir = Join-Path $StagingDir "models\vosk"
New-Item -ItemType Directory -Force -Path $StageVoskDir | Out-Null

foreach ($m in $VoskModels) {
    $src = Join-Path $RepoRoot "models\vosk\$m"
    if (-not (Test-Path $src)) {
        $src = Join-Path $env:LOCALAPPDATA "Vocalis\models\vosk\$m"
    }
    if (-not (Test-Path $src)) {
        throw "Thiếu model Vosk '$m'. Chạy scripts\fetch-deps.ps1 trước khi đóng gói."
    }
    Copy-Item -Recurse -Force $src (Join-Path $StageVoskDir $m)
}

# 5. Nếu -FullOffline thì đóng gói thêm Whisper small-q5_1
if ($FullOffline) {
    $StageWhisperDir = Join-Path $StagingDir "models\whisper"
    New-Item -ItemType Directory -Force -Path $StageWhisperDir | Out-Null
    $whisperSrc = Join-Path $RepoRoot "models\whisper\ggml-small-q5_1.bin"
    if (-not (Test-Path $whisperSrc)) {
        $whisperSrc = Join-Path $env:LOCALAPPDATA "Vocalis\models\whisper\ggml-small-q5_1.bin"
    }
    if (-not (Test-Path $whisperSrc)) {
        throw "Thiếu ggml-small-q5_1.bin cho bản -FullOffline."
    }
    Copy-Item -Force $whisperSrc (Join-Path $StageWhisperDir "ggml-small-q5_1.bin")
}

# 6. Copy tài liệu giấy phép
foreach ($doc in @("README.md", "LICENSE", "THIRD_PARTY_LICENSES.md")) {
    Copy-Item -Force (Join-Path $RepoRoot $doc) (Join-Path $StagingDir $doc)
}

# 7. Chạy Inno Setup Compiler (ISCC.exe)
$isccArgs = @(
    "/DStagingDir=$StagingDir",
    "/DOutputDir=$DistDir"
)
if ($FullOffline) { $isccArgs += "/DFULL_OFFLINE" }
if ($UiAccess)    { $isccArgs += "/DUIACCESS" }
$isccArgs += (Join-Path $RepoRoot "installer\vocalis.iss")

Write-Host "Running ISCC: $IsccPath $($isccArgs -join ' ')"
& $IsccPath @isccArgs
if ($LASTEXITCODE -ne 0) {
    throw "ISCC.exe thất bại (exit code $LASTEXITCODE)"
}

$outName = if ($FullOffline) { "VocalisSetup-FullOffline.exe" } elseif ($UiAccess) { "VocalisSetup-UiAccess.exe" } else { "VocalisSetup.exe" }
$outFile = Join-Path $DistDir $outName
$sizeBytes = (Get-Item $outFile).Length
$sizeMB = [Math]::Round($sizeBytes / 1MB, 2)
$sha256 = (Get-FileHash -Path $outFile -Algorithm SHA256).Hash.ToLowerInvariant()

Write-Host ""
Write-Host "=== PACKAGING COMPLETE ==="
Write-Host "Output  : $outFile"
Write-Host "Size    : $sizeMB MB ($sizeBytes bytes)"
Write-Host "SHA-256 : $sha256"
if (-not $FullOffline -and $sizeMB -ge 120) {
    Write-Warning "Kích thước bộ cài chuẩn ($sizeMB MB) >= 120 MB!"
}
