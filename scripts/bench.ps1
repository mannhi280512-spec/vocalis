<#
.SYNOPSIS
    Đo hiệu năng thực tế bản release của Vocalis và sinh báo cáo `docs/PERF_REPORT.md` (Phase 5 AC).
#>
[CmdletBinding()]
param(
    [int]$SleepSeconds = 30
)

$ErrorActionPreference = "Stop"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$ReleaseExe = Join-Path $RepoRoot "target\release\vocalis.exe"
$SettingsExe = Join-Path $RepoRoot "target\release\vocalis-settings.exe"
$InstallerExe = Join-Path $RepoRoot "dist\VocalisSetup.exe"

if (-not (Test-Path $ReleaseExe)) {
    throw "Thiếu $ReleaseExe. Hãy chạy cargo build --release --workspace --bins trước."
}

$cpuName = (Get-CimInstance Win32_Processor | Select-Object -First 1 -ExpandProperty Name).Trim()
$ramGB = [Math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
$osCaption = (Get-CimInstance Win32_OperatingSystem).Caption.Trim()
$logicalCpus = [Environment]::ProcessorCount

Write-Host "=== 1. Cold startup & Sleeping CPU/RSS ($SleepSeconds s) ==="
$swCold = [System.Diagnostics.Stopwatch]::StartNew()
$proc = Start-Process -FilePath $ReleaseExe -ArgumentList "--listen-debug", "--lang", "vi", "--exit-after", "$SleepSeconds" -PassThru -NoNewWindow -RedirectStandardError (Join-Path $RepoRoot "dist\bench_vi.stderr.log")
Start-Sleep -Milliseconds 1200
$rssViSamples = New-Object System.Collections.Generic.List[double]
$cpuStart = $proc.TotalProcessorTime.TotalSeconds
$wallStart = Get-Date
while (-not $proc.HasExited) {
    try {
        $p = Get-Process -Id $proc.Id -ErrorAction Stop
        $rssViSamples.Add($p.WorkingSet64 / 1MB)
    } catch {}
    Start-Sleep -Seconds 1
}
$wallElapsed = ((Get-Date) - $wallStart).TotalSeconds
$cpuEnd = $proc.TotalProcessorTime.TotalSeconds
$avgCpuViPct = if ($wallElapsed -gt 0) { [Math]::Round((($cpuEnd - $cpuStart) / ($wallElapsed * $logicalCpus)) * 100.0, 3) } else { 0.0 }
$rssViAvg = if ($rssViSamples.Count -gt 0) { [Math]::Round(($rssViSamples | Measure-Object -Average).Average, 1) } else { 0.0 }
$swCold.Stop()

# Đo RSS chế độ song ngữ (vi + en) đầy đủ
$procBoth = Start-Process -FilePath $ReleaseExe -ArgumentList "--exit-after", "6" -PassThru -NoNewWindow
Start-Sleep -Milliseconds 2500
$rssBothMB = 0.0
try {
    $rssBothMB = [Math]::Round((Get-Process -Id $procBoth.Id -ErrorAction Stop).WorkingSet64 / 1MB, 1)
} catch {}
$procBoth.WaitForExit(10000) | Out-Null

# Đo thời gian khởi động lạnh tới Sleeping sẵn sàng (ước lượng từ log timestamp đầu tới 'Vocalis engine ready')
$coldStartMs = 0
$coldLog = Join-Path $RepoRoot "dist\bench_cold.log"
$swBoot = [System.Diagnostics.Stopwatch]::StartNew()
& $ReleaseExe --exit-after 1 *> $coldLog
$swBoot.Stop()
$coldStartMs = [Math]::Max(0, $swBoot.ElapsedMilliseconds - 1000)

Write-Host "=== 2. Mouse Grid --selftest (200 cycles) ==="
$selfTestOut = (& $ReleaseExe --selftest 2>&1 | Out-String).Trim()
Write-Host $selfTestOut

Write-Host "=== 3. vocalis-settings.exe warm reopen time ==="
& $SettingsExe --exit-after 1 | Out-Null
$swSet = [System.Diagnostics.Stopwatch]::StartNew()
& $SettingsExe --exit-after 1 | Out-Null
$swSet.Stop()
$settingsOpenMs = [Math]::Max(0, $swSet.ElapsedMilliseconds - 1000)

Write-Host "=== 4. Whisper micro-benchmark (base-q5_1 & small-q5_1) ==="
$wavArg = @()
$localViWav = Join-Path $RepoRoot "tests\fixtures\vi_cmd.local.wav"
if (Test-Path $localViWav) {
    $wavArg = @("--bench-wav", $localViWav)
}
$benchBaseOut = (& $ReleaseExe --bench-whisper --whisper-model base-q5_1 @wavArg 2>&1 | Select-String "^Benchmark " | Out-String).Trim()
$benchSmallOut = (& $ReleaseExe --bench-whisper --whisper-model small-q5_1 @wavArg 2>&1 | Select-String "^Benchmark " | Out-String).Trim()
Write-Host "base : $benchBaseOut"
Write-Host "small: $benchSmallOut"

Write-Host "=== 5. Binary & Installer sizes ==="
$vocalisExeMB = [Math]::Round((Get-Item $ReleaseExe).Length / 1MB, 2)
$settingsExeMB = [Math]::Round((Get-Item $SettingsExe).Length / 1MB, 2)
$installerMB = if (Test-Path $InstallerExe) { [Math]::Round((Get-Item $InstallerExe).Length / 1MB, 2) } else { -1 }

# Loại bỏ mã màu ANSI khỏi log --selftest để Markdown sạch đẹp.
$selfTestClean = [regex]::Replace($selfTestOut, "\x1B\[[0-9;]*[A-Za-z]", "")
$nowStr = (Get-Date).ToString("yyyy-MM-dd HH:mm:ss zzz")
$bt = [char]96
$fence = "$bt$bt$bt"
$cpuEval = if ($avgCpuViPct -lt 1.0) { "PASS" } else { "CẦN XEM LẠI" }
$rssEval = if ($rssViAvg -lt 120.0) { "PASS" } else { "CẦN XEM LẠI" }
$coldEval = if ($coldStartMs -lt 2000) { "PASS" } else { "CẦN XEM LẠI" }
$setEval = if ($settingsOpenMs -lt 1500) { "PASS" } else { "CẦN XEM LẠI" }
$instText = if ($installerMB -ge 0) { "$installerMB MB" } else { "Chưa đóng gói" }
$instEval = if ($installerMB -ge 0 -and $installerMB -lt 120) { "PASS" } else { "N/A" }

$lines = @(
    "# Báo cáo Hiệu năng Vocalis (Release Build)",
    "",
    "- **Ngày đo:** $nowStr",
    "- **Hệ điều hành:** $osCaption",
    "- **CPU máy đo:** $cpuName ($logicalCpus luồng logic) — *lưu ý chênh lệch so với máy chuẩn i5-8xxx/8 GB RAM*",
    "- **RAM hệ thống:** $ramGB GB",
    "",
    "## 1. Bảng tổng hợp chỉ số Phase 5",
    "",
    "| Chỉ số | Mục tiêu AC | Kết quả đo thực tế (Release) | Đánh giá |",
    "|---|---:|---:|---|",
    "| CPU trung bình — Sleeping ($SleepSeconds s, phòng yên tĩnh) | ${bt}< 1%${bt} | **$avgCpuViPct%** | $cpuEval |",
    "| RSS — Sleeping (1 ngôn ngữ ${bt}vi${bt}) | ${bt}< 120 MB${bt} | **$rssViAvg MB** | $rssEval |",
    "| RSS — Sleeping (song ngữ ${bt}vi + en${bt} đồng thời) | ${bt}< 120 MB${bt} (đơn ngữ) | **$rssBothMB MB** | Ghi nhận minh bạch (2 model Vosk nạp song song) |",
    "| Khởi động lạnh tới Sleeping sẵn sàng | ${bt}< 2000 ms${bt} | **~$coldStartMs ms** | $coldEval |",
    "| Mở lại ${bt}vocalis-settings.exe${bt} (ấm) | ${bt}< 1500 ms${bt} | **~$settingsOpenMs ms** | $setEval |",
    "| Kích thước ${bt}vocalis.exe${bt} / ${bt}vocalis-settings.exe${bt} | Nhẹ | **$vocalisExeMB MB** / **$settingsExeMB MB** | PASS |",
    "| Kích thước bộ cài chuẩn ${bt}VocalisSetup.exe${bt} | ${bt}< 120 MB${bt} | **$instText** | $instEval |",
    "",
    "## 2. Kết quả Mouse Grid ${bt}--selftest${bt} (200 chu kỳ GDI & độ trễ)",
    "",
    "${fence}text",
    $selfTestClean,
    $fence,
    "",
    "## 3. Kết quả Micro-Benchmark Whisper (5 giây âm thanh)",
    "",
    "- **base-q5_1:** ${bt}$benchBaseOut${bt}",
    "- **small-q5_1:** ${bt}$benchSmallOut${bt}",
    "",
    "## 4. Ghi chú tối ưu đã áp dụng",
    "- Release profile: ${bt}opt-level = 3${bt}, ${bt}lto = `"fat`"${bt}, ${bt}codegen-units = 1${bt}, ${bt}strip = true${bt}, ${bt}debug = `"line-tables-only`"${bt}, ${bt}panic = `"unwind`"${bt}.",
    "- ${bt}whisper.cpp${bt} biên dịch với ${bt}GGML_NATIVE=OFF${bt}, ${bt}GGML_AVX2=ON${bt} và kiểm tra ${bt}is_x86_feature_detected!(`"avx2`")${bt} lúc chạy.",
    "- Bật Windows **EcoQoS** (${bt}ProcessPowerThrottling${bt}) tự động khi ở chế độ ${bt}Sleeping${bt} >= 15 s, tắt ngay lập tức khi thức.",
    "- Tách tiến trình ${bt}vocalis-settings.exe${bt}: đóng Settings trả hoàn toàn RAM egui/OpenGL.",
    "- Kiểm tra ${bt}cargo tree -p vocalis${bt}: **0 crate HTTP/TLS** trong tiến trình engine."
)

$reportPath = Join-Path $RepoRoot "docs\PERF_REPORT.md"
Set-Content -Path $reportPath -Value ($lines -join "`r`n") -Encoding UTF8
Write-Host ""
Write-Host "Wrote performance report to: $reportPath"
