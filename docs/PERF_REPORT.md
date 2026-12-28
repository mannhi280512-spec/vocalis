# Báo cáo Hiệu năng Vocalis (Release Build)

- **Ngày đo:** 2026-12-28 17:25:53 +07:00
- **Hệ điều hành:** Microsoft Windows 10 Pro
- **CPU máy đo:** Intel(R) Core(TM) i3-10105 CPU @ 3.70GHz (8 luồng logic) — *lưu ý chênh lệch so với máy chuẩn i5-8xxx/8 GB RAM*
- **RAM hệ thống:** 15.4 GB

## 1. Bảng tổng hợp chỉ số Phase 5

| Chỉ số | Mục tiêu AC | Kết quả đo thực tế (Release) | Đánh giá |
|---|---:|---:|---|
| CPU trung bình — Sleeping (15 s, phòng yên tĩnh) | `< 1%` | **0.165%** | PASS |
| RSS — Sleeping (1 ngôn ngữ `vi`) | `< 120 MB` | **86.1 MB** | PASS |
| RSS — Sleeping (song ngữ `vi + en` đồng thời) | `< 120 MB` (đơn ngữ) | **201.5 MB** | Ghi nhận minh bạch (2 model Vosk nạp song song) |
| Khởi động lạnh tới Sleeping sẵn sàng | `< 2000 ms` | **~747 ms** | PASS |
| Mở lại `vocalis-settings.exe` (ấm) | `< 1500 ms` | **~302 ms** | PASS |
| Kích thước `vocalis.exe` / `vocalis-settings.exe` | Nhẹ | **7 MB** / **11.98 MB** | PASS |
| Kích thước bộ cài chuẩn `VocalisSetup.exe` | `< 120 MB` | **77.28 MB** | PASS |

## 2. Kết quả Mouse Grid `--selftest` (200 chu kỳ GDI & độ trễ)

```text
2026-12-28T10:25:35.477022Z  INFO ui_overlay::feedback::tts: Initialized offline Windows TTS engine sapi_ready=true has_vi_voice=false
2026-12-28T10:25:38.738473Z  INFO ui_overlay::ui_thread::win_ui: Win32 UI thread exited cleanly
SelfTest Grid (200 cycles): GDI before=2, after=2 (delta=0), first_show=10.30ms, max_show=26.23ms
SelfTest PASSED!
```

## 3. Kết quả Micro-Benchmark Whisper (5 giây âm thanh)

- **base-q5_1:** `Benchmark ggml-base-q5_1.bin: audio=5.00s, decode=2.21s, RTF=0.442 -> gợi ý tier: small-q5_1`
- **small-q5_1:** `Benchmark ggml-small-q5_1.bin: audio=5.00s, decode=9.18s, RTF=1.835 -> gợi ý tier: base-q5_1`

## 4. Ghi chú tối ưu đã áp dụng
- Release profile: `opt-level = 3`, `lto = "fat"`, `codegen-units = 1`, `strip = true`, `debug = "line-tables-only"`, `panic = "unwind"`.
- `whisper.cpp` biên dịch với `GGML_NATIVE=OFF`, `GGML_AVX2=ON` và kiểm tra `is_x86_feature_detected!("avx2")` lúc chạy.
- Bật Windows **EcoQoS** (`ProcessPowerThrottling`) tự động khi ở chế độ `Sleeping` >= 15 s, tắt ngay lập tức khi thức.
- Tách tiến trình `vocalis-settings.exe`: đóng Settings trả hoàn toàn RAM egui/OpenGL.
- Kiểm tra `cargo tree -p vocalis`: **0 crate HTTP/TLS** trong tiến trình engine.
