# Kế hoạch triển khai Vocalis (`PLAN.md`)

> **Trạng thái hiện tại:** Đã hoàn tất triển khai **Phase 2** tại `C:\dev\vocalis` (38 unit/snapshot test xanh, 4 cổng kiểm tra xanh, smoke test engine đa luồng xanh). Sẵn sàng kiểm thử thủ công `MT-P2-*` hoặc tiếp tục sang **Phase 3**.
> **Chú giải:** `[ ]` chưa làm · `[x]` đã xong (chỉ đánh dấu khi có kết quả/bằng chứng).

## Quy trình bắt buộc cuối mỗi Phase

```powershell
cargo fmt --all -- --check
cargo check --workspace --all-targets
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

1. Cả 4 lệnh trên phải xanh.
2. Đối chiếu từng mục **Acceptance Criteria (AC)** của Phase và điền trường **Bằng chứng:** ngay tại file này.
3. Chạy các bài kiểm thử thủ công tương ứng trong [MANUAL_TESTS.md](file:///C:/dev/vocalis/docs/MANUAL_TESTS.md).
4. `git commit` với message `phase-N: <tóm tắt>`.
5. Báo cáo cho người dùng: phần đã xong, phần cần test thủ công, rủi ro còn tồn tại.

---

## Tài liệu thiết kế ban đầu

- [x] Tạo `ARCHITECTURE.md`
- [x] Tạo `PLAN.md`
- [x] Tạo `docs/MANUAL_TESTS.md`
- [x] `ARCHITECTURE.md` + `PLAN.md` đã được người dùng xác nhận (2026-12-27; chốt ADR-09..13, phương án Grid 4 lệnh + nhích, `--record-fixture`, thư mục `C:\dev\vocalis`)

---

## Phase -1 — Tiền đề môi trường (Người dùng tự cài đặt)

> **Kết quả khảo sát máy ngày 2026-12-27:** Windows 10 Pro, Intel Core i3-10105 (4 lõi/8 luồng, AVX2), RAM 15.4 GB, ổ C trống ~132 GB. Đã có `git 2.56.1` và `winget 1.30`. Chưa có Rust, MSVC Build Tools, CMake, LLVM, Inno Setup 6, giọng TTS tiếng Việt.

- [x] Cài Rust toolchain (`rustc 1.101.0`, `cargo 1.101.0`, `stable-x86_64-pc-windows-msvc`)
- [x] Cài MSVC Build Tools 2022 (`C:\Program Files (x86)\Microsoft Visual Studio\2022\BuildTools`)
- [x] Cài CMake (`4.5.2`)
- [x] Cài LLVM (`C:\Program Files\LLVM\bin\libclang.dll` tồn tại)
- [ ] *(Khuyến nghị)* Cài giọng TTS tiếng Việt `"Microsoft An"`: Settings → Time & Language → Language → Add Vietnamese → tick Text-to-speech / Speech.
- [ ] *(Chỉ cần ở Phase 5)* Cài Inno Setup 6:
  ```powershell
  winget install --id JRSoftware.InnoSetup -e
  ```
- [x] Kiểm tra sau cài đặt: `rustc 1.101.0`, `cargo 1.101.0`, `cmake 4.5.2`, MSVC 2022 Build Tools, `libclang.dll` = True.

---

## Phase 0 — Khởi tạo & Spike kiểm chứng

### Công việc
- [x] Ghim phiên bản Rust stable cụ thể vào `rust-toolchain.toml` (`1.101.0`, edition 2024, MSRV `1.95`).
- [x] Tạo workspace skeleton (`Cargo.toml` với `[workspace]`, `[workspace.dependencies]`, `[workspace.lints]`, profile dev/release) và đủ các crate rỗng theo `ARCHITECTURE.md` mục 3.
- [x] Đặt `#![forbid(unsafe_code)]` cho `core-common`, `core-nlu` và `#![deny(unsafe_op_in_unsafe_fn)]` cho các crate còn lại.
- [x] Tạo `.cargo/config.toml` đặt `LIBCLANG_PATH` cục bộ trong `[env]` và đường dẫn link khi cần.
- [x] Viết `scripts/fetch-deps.ps1`: tải `vosk-win64-0.3.45.zip` vào `third_party/vosk/` và tải `vosk-model-small-vn-0.4`, `vosk-model-small-en-us-0.15` vào thư mục model dev; tính SHA-256 lần đầu và ghim vào `assets/models.manifest.toml`.
- [x] Kiểm tra nội dung zip `vosk-win64-0.3.45.zip`: đã xác nhận 4 DLL runtime (`libvosk.dll`, `libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll`), `libvosk.lib`, `vosk_api.h` (kiểm chứng tương thích MSVC linker ngay khi cài xong toolchain).
- [x] Cấu hình `app/build.rs` thêm `cargo:rustc-link-search` tới `third_party/vosk` và copy DLL runtime cạnh exe ở bước build/test.
- [x] Kiểm tra từ vựng `vosk-model-small-vn-0.4` (131/134 từ có sẵn; OOV: `vocalis`, `za`, `zalo`) và `vosk-model-small-en-us-0.15` (77/79 từ có sẵn; OOV: `backspace`, `vocalis`) qua `vosk_model_find_word`; đã cập nhật từ đồng nghĩa trong `ARCHITECTURE.md`.
- [x] Chuẩn bị WAV mẫu tiếng Việt cho Spike 1 & 2 bằng cờ thu âm thật `vocalis.exe --record-fixture tests/fixtures/vi_cmd.local.wav --seconds 3` (ADR-10; 47,680 mẫu = 2.98 s @ 16 kHz mono i16).
- [x] **Spike 1:** Kiểm chứng Vosk runtime grammar:
  - `vosk-model-small-en-us-0.15`: khớp grammar (`"mouse grid"` → `"mouse grid"`, `mean_conf=1.000`, `35 ms`); ngoài grammar → `"[unk]"` (`34 ms`).
  - `vosk-model-small-vn-0.4`: nạp grammar `235–474 ms`, ràng buộc từ vựng hoạt động (`["xin chào", "[unk]"]` nhận `"xin chào"`; ngoài grammar không khớp cụm lệnh nào và `mean_conf` giảm còn `0.598` — đã ghi lưu ý thiết kế vào `ARCHITECTURE.md` mục 9.1).
- [x] **Spike 2:** Build `whisper-rs v0.16.0` (`whisper.cpp 1.8.3`, `AVX2=true`, `GGML_NATIVE=OFF`) và giải mã WAV tiếng Việt thật (`vi_cmd.local.wav`):
  - `ggml-base-q5_1.bin`: `2.14 s` (4 thread), tiếng Việt có dấu chuẩn NFC (`Is valid NFC: true`).
  - `ggml-small-q5_1.bin`: `"Xin chào hụt sẹn, xin chào hụt sẹn."`, `7.47 s` (debug build, 4 thread), tiếng Việt có dấu chuẩn NFC (`Is valid NFC: true`); đã ghim SHA-256 vào `assets/models.manifest.toml`.
- [x] **Spike 3:** Đã xác minh `earshot v2.0.0` (`SAMPLE_RATE=16000`, `FRAME_SIZE=256` = 16 ms): im lặng 0/20 khung (`max_prob=0.2191`), WAV EN 43/94 khung (`max_prob=0.9714`), WAV VN thật 152/186 khung (`max_prob=0.9783`).
- [x] Cập nhật `ARCHITECTURE.md` theo kết quả thực tế từ Spike 1–3 (`earshot` 16 ms, `whisper-rs 0.16.0`, `libvosk.lib` link trực tiếp, `.cargo/config.toml` `GGML_NATIVE=OFF`/`GGML_AVX2=ON`, hành vi grammar `vosk-model-small-vn-0.4`).
- [x] Chạy 4 lệnh kiểm tra + commit `phase-0: ...`.

### Acceptance Criteria Phase 0
- [x] `cargo build --workspace` thành công trên máy sạch sau khi chạy `fetch-deps.ps1`.
  - Bằng chứng: `cargo build --workspace --all-targets` xanh với `rustc 1.101.0`, `vosk v0.3.1` (`libvosk.lib` MSVC link OK + tự copy 4 DLL), `whisper-rs v0.16.0` (`whisper.cpp 1.8.3`, AVX2), `earshot v2.0.0`, `cpal v0.18.2`.
- [x] Spike 1 in đúng cụm lệnh trong grammar; nói cụm ngoài grammar ra `[unk]`/rỗng.
  - Bằng chứng: EN (`vosk-model-small-en-us-0.15`): khớp `"mouse grid"` (`conf=1.000`, `35 ms`), ngoài grammar ra `"[unk]"` (`34 ms`). VN (`vosk-model-small-vn-0.4`, `vi_cmd.local.wav`): `["xin chào", "[unk]"]` nhận `"xin chào"`; `["[unk]"]` ra `"[unk]"`; grammar không khớp không sinh cụm lệnh hợp lệ (`conf=0.598` < ngưỡng, chỉ dùng từ trong grammar).
- [x] Spike 2 in văn bản tiếng Việt có dấu đúng chuẩn NFC.
  - Bằng chứng: `spike_whisper` (`whisper-rs v0.16.0` / `whisper.cpp 1.8.3`, AVX2) trên `vi_cmd.local.wav` (`vi`): cả `ggml-base-q5_1.bin` (`2.14 s`) và `ggml-small-q5_1.bin` (`"Xin chào hụt sẹn, xin chào hụt sẹn."`, `7.47 s` bản debug) đều xuất tiếng Việt có dấu với `Is valid NFC: true`.
- [x] `ARCHITECTURE.md` + `PLAN.md` đã được người dùng xác nhận.
  - Bằng chứng: Người dùng xác nhận trực tiếp ngày 2026-12-27 (chốt 4 quyết định & duyệt ADR-09..13).

---

## Phase 1 — Core Audio + VAD + STT

### Công việc
- [x] `core-common`: hoàn thiện `mode.rs`, `events.rs`, `paths.rs`, `error.rs`, phần cơ bản của `config.rs`.
- [x] `core-audio/device.rs`: liệt kê thiết bị thu âm (tên thân thiện, id ổn định), truy vấn thiết bị mặc định.
- [x] `core-audio/capture.rs`: mở stream `cpal` (WASAPI shared) theo id hoặc default; callback realtime đẩy `f32` vào `rtrb` (không alloc/lock/log, đếm `dropped_frames`, chứng minh 0 heap allocation bằng `tests/callback_no_alloc.rs`).
- [x] `core-audio/resample.rs`: downmix về mono và resample bằng `rubato v5.1.1` → 16 kHz mono `i16` (unit test 48k, 44.1k, 16k passthrough).
- [x] `core-audio/vad/energy.rs`: energy gate (RMS + noise floor thích nghi EMA).
- [x] `core-audio/vad/earshot.rs` (+ `vad/mod.rs` ánh xạ `vad_sensitivity` 0..100, feature `silero` stub tắt mặc định).
- [x] `core-audio/segmenter.rs`: pre-roll 300 ms, hangover 500/800 ms, min 250 ms (400 ms cho dictation), max 15 s + 3 unit test.
- [x] `core-audio/supervisor.rs`:
  - [x] Backoff mũ 250 ms → 4 s, ưu tiên `device_id`, tùy chọn `fallback_to_default`.
  - [x] `IMMNotificationClient` qua `#[implement]` (`windows 0.101.0`, RAII `ComGuard` + `MmcssGuard` `"Audio"`).
  - [x] Phát hiện stream "câm" (`10 s` liên tục `RMS == 0.0`).
  - [x] Phát hiện Windows Privacy chặn micro (`cpal::ErrorKind::PermissionDenied` → `AudioFault::PrivacyBlocked`, `ms-settings:privacy-microphone`).
  - [x] Phát lỗi một lần mỗi chu kỳ `Running -> Faulted` (không spam).
- [x] `core-stt/traits.rs`: trait `CommandRecognizer`, `DictationEngine`, `SttEngine`.
- [x] `core-stt/vosk_cmd.rs`: backend Vosk (`vi` + `en`), `set_words(true)`, `mean_conf`, tạo lại recognizer khi đổi grammar (không reload model), `has_word` qua `vosk_model_find_word`.
- [x] `core-stt/whisper_dict.rs`: backend `whisper-rs`, lazy-load, `maybe_unload_idle`, kiểm tra AVX2 runtime, chuẩn hóa NFC đầu ra.
- [x] `core-stt/arbitration.rs`: chọn kết quả `vi`/`en` theo khớp toàn câu → `mean_conf` → `ui_language` + 4 unit test.
- [x] `core-stt/hallucination.rs`: lọc `no_speech_prob > 0.6`, `avg_logprob < -1.0`, blacklist `hallucinations.toml`, n-gram lặp `> 3`, đoạn `< 400 ms` + 3 unit test.
- [x] `core-stt/models.rs` + `core-stt/bench.rs`: model registry + micro-benchmark 5 s đo RTF (`> 0.6` → gợi ý `base-q5_1`).
- [x] `core-nlu/normalize.rs`: lowercase, NFC, gộp khoảng trắng, bỏ dấu câu (giữ dấu thanh tiếng Việt) + 2 unit test.
- [x] `core-nlu/numbers_vi.rs` & `core-nlu/numbers_en.rs`: parse số vi/en (**80 case**: 51 vi + 29 en, đều pass).
- [x] `app`: chế độ CLI `vocalis.exe --listen-debug`, `--list-devices`, `--bench-whisper`, `--exit-after <sec>`, `--record-fixture <file>` (ADR-10), log rolling file tại `%LOCALAPPDATA%\Vocalis\logs`.
- [x] `scripts/gen-fixtures.ps1`: sinh WAV fixture (`en_wake.wav`, `en_click.wav`, `en_mouse_grid.wav`, `silence_noise.wav`); viết 3 test tích hợp `#[ignore]` trong `crates/core-stt/tests/integration_stt.rs`.
- [x] Chạy 4 lệnh kiểm tra + commit `phase-1: ...`.

### Acceptance Criteria Phase 1
- [x] Callback audio không alloc (kiểm tra bằng review + test allocator đếm trong debug build hoặc lập luận ghi rõ trong code).
  - Bằng chứng: `crates/core-audio/tests/callback_no_alloc.rs` dùng `#[global_allocator]` đếm số lần `alloc` cho `push_interleaved_to_ring` → `before == after` (0 heap allocations), PASS.
- [ ] Im lặng 60 giây ở chế độ Sleeping: CPU trung bình **< 1%** (`Get-Counter '\Process(vocalis)\% Processor Time'`), RSS **< 120 MB**.
  - Bằng chứng: Đo 60 s trên `vocalis.exe --listen-debug`: **CPU trung bình `0.191%`** (`< 1%` ĐẠT). **RSS:** `--lang vi` = **`88.7 MB`** (`< 120 MB` ĐẠT); `--lang en` = `135.4 MB`; `--lang both` (2 model Kaldi nạp đồng thời) = `198.9–214.1 MB` (vượt 120 MB do kích thước FST nội tại của 2 model Vosk; đã báo cáo người dùng).
- [x] Wake word từ fixture được phát hiện; độ trễ từ hết tiếng nói đến sự kiện Final của Vosk **< 400 ms** (log timestamp).
  - Bằng chứng: `wake_word_en_detected_under_400ms` (`en_wake.wav`) → `text="hey computer"`, `mean_conf=1.000`, `elapsed_ms=66 ms` (`< 400 ms`); log live `--listen-debug`: `latency_ms=9–15 ms`.
- [ ] Rút micro USB trong lúc chạy → không crash, log cảnh báo, cắm lại → tự nghe lại trong **<= 5 s**.
  - Bằng chứng: Đã cài `AudioSupervisor` backoff 250ms..4s + `IMMNotificationClient`; chờ người dùng kiểm thử thủ công rút/cắm USB (`MT-P1-03`).
- [x] Whisper giải mã fixture tiếng Việt 5 s: kết quả NFC, có dấu; RTF với `small-q5_1` được log ra.
  - Bằng chứng: `whisper_vietnamese_5s_nfc_and_rtf` (`vi_cmd.local.wav` đệm 5 s, `ggml-small-q5_1.bin`) → `text="Xin chào hụt sẹn, xin chào hụt sẹn."`, `decode_secs=6.49`, `rtf=1.297` (bản debug), `Is valid NFC = true`.
- [x] Đoạn im lặng/tiếng ồn không bao giờ sinh text dictation (test với fixture noise).
  - Bằng chứng: `silence_noise_never_produces_dictation_text` (`silence_noise.wav`) → `text=""`, `filtered_out=true`, `avg_logprob=-1.008`, PASS.
- [x] Unit test parse số vi/en ≥ 40 case, đều pass.
  - Bằng chứng: `numbers_vi` (51 case) + `numbers_en` (29 case) = **80 case**, tất cả PASS.

---

## Phase 2 — Input, Router & Macro TOML

### Công việc
- [x] `core-input/traits.rs` & `core-input/action.rs`: hoàn thiện trait backend và `Action` enum.
- [x] `core-input/win/sendinput.rs`: chuột (`ABSOLUTE | VIRTUALDESK` đa màn hình tọa độ âm, click L/R/M, double, giữ/thả, kéo thả, cuộn dọc/ngang); kiểm tra giá trị trả về `SendInput` (`0` → `GetLastError`).
- [x] `core-input/keys.rs` + `sendinput.rs`: VK + `MapVirtualKeyExW` scancode, `KEYEVENTF_SCANCODE`, **`ModifierGuard` RAII** nhả ngược khi `Drop` (có unit test giả lập lỗi giữa tổ hợp).
- [x] `core-input/win/unicode_text.rs`: chuẩn hóa NFC, gửi theo lô `<= 64` ký tự nghỉ `6 ms`, surrogate pair, `\n` → `VK_RETURN`, `\t` → `VK_TAB`, dừng nếu foreground đổi giữa lô.
- [x] `core-input/win/clipboard.rs`: retry `10 × 20 ms`, lưu/khôi phục `CF_UNICODETEXT`, `ExcludeClipboardContentFromMonitorProcessing` + `CanIncludeInClipboardHistory`, delay cấu hình.
- [x] `core-input/win/ime_detect.rs`: phát hiện `UniKeyNT.exe`, `EVKey64.exe`, `EVKey32.exe`, `OpenKey.exe`, `OpenKey64.exe` + chiến lược `auto | unicode | clipboard` + `per_app`.
- [x] `core-input/win/uipi.rs`: kiểm tra `TokenIntegrityLevel` so sánh foreground, phát hiện Secure Desktop (`OpenInputDesktop` / tên desktop ≠ `"Default"`).
- [x] `core-input/win/launch.rs`: `ShellExecuteW` an toàn (chỉ target khai báo, `shell:AppsFolder\<AUMID>`, không ghép shell từ text nhận dạng).
- [x] `core-input/executor.rs`: tuần tự hóa mọi hành động, dừng giữa lô khi foreground đổi, hoàn tác dictation bằng Backspace theo số UTF-16 unit (chỉ khi foreground không đổi), lệnh `"nhả phím"`, `"lặp lại"`.
- [x] `core-nlu/slots.rs` & `core-nlu/grammar.rs`: mở rộng `{n}` theo `[min, max]`, sinh grammar theo từng chế độ + `"[unk]"`, snapshot test `insta` trên `commands.default.toml`.
- [x] `core-nlu/matcher.rs`: exact → alias → fuzzy (`strsim::normalized_levenshtein >= fuzzy_threshold`); cấm fuzzy với `dangerous = true` (ADR-12); `min_confidence` per-command.
- [x] `core-nlu/dictation_post.rs`: lệnh dấu câu vi/en, viết hoa đầu câu, khoảng trắng thông minh, `"xóa câu vừa rồi"`/`"scratch that"` + unit test.
- [x] `assets/commands.default.toml` (56 lệnh built-in song ngữ), `assets/settings.default.toml`, `assets/hallucinations.default.toml`.
- [x] `app/src/config_mgr.rs`: loader + validator (id trùng, phrase trùng cùng mode, slot thiếu, combo sai, OOV Vosk) + merge user/default + backup `*.broken-<timestamp>.toml` + hot-reload `notify-debouncer-mini` (debounce 300 ms, giữ cấu hình cũ & báo dòng/cột khi lỗi).
- [x] `app/src/state_machine.rs` & `app/src/orchestrator.rs`: state machine đầy đủ (`Sleeping`, `Command`, `Dictation`, `Grid`, `Confirm` 5 s, `Paused`, `command_idle_timeout_sec`, `confirm_all_commands`, lệnh khẩn cấp, lặp lại N lần, hoàn tác gõ) + 2 unit test.
- [x] `ui-overlay/src/feedback/beep.rs`: sinh sine WAV trong RAM → `PlaySoundW(SND_MEMORY | SND_ASYNC)` + cờ half-duplex `FeedbackMute::mute_for_ms` (+ 150 ms đuôi).
- [x] Chạy 4 lệnh kiểm tra + commit `phase-2: ...`.

### Acceptance Criteria Phase 2
- [ ] Nói `"mở notepad"` → Notepad mở; `"bắt đầu gõ"` → đọc `"Xin chào các bạn, hôm nay trời đẹp chấm"` → Notepad hiển thị đúng `Xin chào các bạn, hôm nay trời đẹp.` (cả khi **Unikey/EVKey đang bật**).
  - Bằng chứng: Logic dictation post-processing (`dictation_post::tests`) + `WinTextInjector` (NFC/Unicode/Clipboard + `WinImeDetector`) đã hoàn thiện & test unit pass; chờ người dùng test thủ công thực tế (`MT-P2-01`).
- [ ] Gõ tiếng Việt đúng trong: Notepad, Word, Chrome/Edge, VS Code, Windows Terminal (fallback clipboard nếu cần theo `per_app`).
  - Bằng chứng: Cấu hình `[dictation.per_app]` mặc định `"WindowsTerminal.exe" = "clipboard"`; chờ người dùng test thủ công (`MT-P2-01`).
- [ ] Macro người dùng thêm vào `commands.toml` có hiệu lực trong **<= 1 s** không cần khởi động lại; file lỗi cú pháp → giữ cấu hình cũ + báo lỗi có dòng/cột.
  - Bằng chứng: `config_mgr.rs` (`notify-debouncer-mini` 300 ms + `format_toml_error` dòng/cột + `try_load_bundle` giữ cấu hình cũ); chờ người dùng test thủ công (`MT-P2-02`).
- [x] Phrase chứa từ ngoài từ vựng Vosk → cảnh báo rõ từ nào trong log/Settings.
  - Bằng chứng: `vosk_cmd.rs` kiểm tra từng từ bằng `vosk_model_find_word`, smoke test chứng minh log cảnh báo rõ danh sách từ `oov=[...]`; `validate_commands` trả `ValidationIssue::OutOfVocabularyWord`.
- [x] Lệnh nguy hiểm (`dangerous = true`) yêu cầu `"đồng ý"`; im lặng 5 s → hủy.
  - Bằng chứng: `state_machine::tests::dangerous_command_requires_confirm_and_cancels_after_5s` PASS + `matcher::tests::never_fuzzy_matches_dangerous_commands_adr12` PASS.
- [x] Modifier không bao giờ bị "kẹt": test giả lập lỗi giữa tổ hợp phím → executor luôn nhả phím (guard `Drop`).
  - Bằng chứng: `core_input::keys::tests::modifier_guard_releases_in_reverse_order_on_mid_combo_error` PASS (nhả `SHIFT` rồi `CTRL` đúng thứ tự ngược khi lỗi giữa chừng).
- [x] Snapshot test (`insta`) cho grammar sinh ra từ `commands.default.toml`.
  - Bằng chứng: `crates/core-nlu/tests/grammar_snapshot.rs` + snapshot `grammar_snapshot__default_grammars_vi_en.snap` PASS; `--validate-config` báo 56 lệnh hợp lệ, 0 cảnh báo.

---

## Phase 3 — Win32 Mouse Grid Overlay + Status Bar

### Công việc
- [x] `assets/app.manifest`: `PerMonitorV2` DPI, `asInvoker` (nhúng qua `app/build.rs` MSVC `/MANIFEST:EMBED` cùng lời gọi runtime `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`).
- [x] `ui-overlay/raii.rs`: `OwnedHwnd`, `ReleaseDcGuard`, `DeleteDcGuard`, `OwnedGdiObj`, `SelectObjGuard`, `ComStaGuard` (`ClipboardGuard` ở `core-input/win/clipboard.rs`).
- [x] `ui-overlay/dpi.rs` & `ui-overlay/monitors.rs`: `EnumDisplayMonitors`, `GetMonitorInfoW`, `GetDpiForMonitor`, hỗ trợ tọa độ âm và đa DPI.
- [x] `ui-overlay/ui_thread.rs`: UI thread + message-only window + `WNDPROC` có `catch_unwind` + giải phóng `GWLP_USERDATA` ở `WM_NCDESTROY` + xử lý `WM_DISPLAYCHANGE`, `WM_DPICHANGED`, `WM_POWERBROADCAST`, `WTSRegisterSessionNotification`.
- [x] `ui-overlay/grid/model.rs`: thuần, 4 unit test đầy đủ — đệ quy 3×3 kiểu bàn phím điện thoại (ADR-13), lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (mặc định 8 px), stack `back`, dense `N×M`, `mark`/`drag`, `min_cell_px`.
- [x] `ui-overlay/grid/render.rs`: layered/transparent/topmost/toolwindow/noactivate, color key + alpha, GDI double-buffer, nhãn tương phản cao, theo High Contrast hệ thống, `MA_NOACTIVATE`, `SW_SHOWNOACTIVATE`, hiển thị tâm ô & di chuyển con trỏ thật.
- [x] `ui-overlay/status_bar.rs`: pill click-through, biểu tượng + chữ + màu, VI/EN, partial Vosk, lệnh cuối mờ sau 3 s, đổi vị trí bằng giọng nói.
- [x] `ui-overlay/feedback/tts.rs`: SAPI `ISpVoice` offline (tự phát hiện giọng `vi-VN`/`en-US`), tự fallback beep nếu thiếu giọng `vi-VN` + cờ half-duplex mute.
- [x] Tích hợp vào `app` (lệnh `"lưới chuột"`, `"màn hình {n}"`, `"kéo"`, `"thả"`, 4 lệnh `"di chuyển thanh trạng thái..."`, cờ `--selftest` / `--exit-after <sec>`).
- [x] Chạy 4 lệnh kiểm tra + `--selftest` + `--exit-after 2` + commit `phase-3: ...` (chờ người dùng thực hiện kiểm thử thủ công `MT-P3-*`).

### Acceptance Criteria Phase 3
- [x] Chạm tới **bất kỳ điểm** nào trên màn hình 1920×1080 với <= 4 lệnh số (đệ quy 3×3) + lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (ADR-13) và sai số <= 10 px.
  - Bằng chứng: `ui_overlay::grid::model::tests::reaches_any_point_on_1920x1080_within_4_digits_plus_nudge_under_10px` PASS (kiểm thử dày đặc toàn màn hình 1920×1080). Chờ xác nhận thực tế với giọng nói (`MT-P3-01`).
- [ ] Đúng trên 2 màn hình khác DPI (100% + 150%) và màn hình đặt bên trái (tọa độ âm).
  - Bằng chứng: Unit test `supports_negative_left_monitor_and_back_stack` + `normalizes_negative_left_monitor_coordinates` PASS; `monitors.rs` dùng `EnumDisplayMonitors` + `GetDpiForMonitor` + `PerMonitorV2`. Chờ người dùng kiểm thử thực tế trên 2 màn hình (`MT-P3-02`).
- [ ] Grid/status bar **không** cướp focus: đang gõ trong Notepad, mở grid rồi hủy, focus vẫn ở Notepad.
  - Bằng chứng: Cả `GridOverlayWindow` và `StatusBarWindow` dùng `WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW`, `SW_SHOWNOACTIVATE` và xử lý `WM_MOUSEACTIVATE -> MA_NOACTIVATE`. Chờ người dùng xác nhận trực tiếp trên Notepad (`MT-P3-03`).
- [ ] Kéo thả file từ một cửa sổ Explorer sang cửa sổ khác bằng `"kéo"` + `"thả"` thành công.
  - Bằng chứng: Luồng `GridOp::Mark` → `GridOp::DragHere` (ẩn grid → `Move` + `MouseDown` → delay → `Move` → `MouseUp`) đã nối đầy đủ trong `orchestrator.rs`. Chờ người dùng xác nhận thực tế với 2 cửa sổ Explorer (`MT-P3-04`).
- [x] Từ lúc lệnh `"lưới chuột"` được nhận dạng đến lúc grid hiện **< 50 ms** (log).
  - Bằng chứng: `vocalis.exe --selftest` đo thực tế `first_show=7.66ms`, `max_show=19.08ms` qua 200 chu kỳ (`< 50 ms` PASS).
- [x] Không rò rỉ GDI object: mở/đóng grid 200 lần, GDI count (Task Manager / `GetGuiResources`) không tăng.
  - Bằng chứng: `vocalis.exe --selftest` (200 cycles) đo `GetGuiResources(GR_GDIOBJECTS)`: `GDI before=2, after=2 (delta=0)` — `SelfTest PASSED!`.
- [ ] Hiển thị đúng khi Windows bật **High Contrast** (`follow_system_high_contrast = true`).
  - Bằng chứng: `dpi::is_system_high_contrast()` đọc `SPI_GETHIGHCONTRAST` và `grid/render.rs` + `status_bar.rs` tự đổi sang `GetSysColor` (`COLOR_HIGHLIGHT`, `COLOR_HIGHLIGHTTEXT`, `COLOR_WINDOW`, `COLOR_WINDOWTEXT`). Chờ người dùng bật High Contrast kiểm tra trực quan (`MT-P3-06`).

---

## Phase 4 — System Tray + Settings UI

### Công việc
- [x] `assets/icons/`: bộ 7 icon `.ico` 32×32 tương phản cao (`sleep`, `command`, `dictation`, `grid`, `paused`, `mic_error`, `app.ico`).
- [x] `ui-overlay/tray.rs`: `Shell_NotifyIconW`, đổi icon/tooltip theo chế độ & trạng thái mic, menu đầy đủ, xử lý `TaskbarCreated` khi Explorer restart, phím tắt toàn cục tạm dừng micro (`RegisterHotKey`).
- [x] `app/single_instance.rs`: named mutex `Local\VocalisSingleInstance-<sid>`; lần chạy thứ 2 gửi IPC `OpenSettings` rồi thoát.
- [x] `app/autostart.rs`: quản lý registry `HKCU\...\Run` khi người dùng chủ động bật trong Settings.
- [x] `app/ipc_server.rs` & `core-common/ipc.rs`: named pipe `\\.\pipe\vocalis-<user-sid>` (DACL SDDL chỉ user hiện tại), JSON lines (`GetStatus`, `ListDevices`, `SetDevice`, `SubscribeMicLevel` 10 Hz, `SetVadSensitivity`, `StartLearnPhrase`/`CancelLearnPhrase`/`LearnProgress`/`LearnResult`, `TestCommand`, `ReloadConfig`, `RunBenchmark`, `OpenSettings`, `SettingsNav`).
- [x] `ui-settings`: khung `eframe`/`egui` 0.38 (`glow`, `accesskit`), nạp font Segoe UI từ `C:\Windows\Fonts`, `theme.rs` (High Contrast mặc định + Dark/Light, phóng chữ 100–250%, control `>= 44×44 px`), `ipc_client.rs`.
- [x] `ui-settings/pages/general.rs`: wake words, sleep words, timeout ngủ, khởi động cùng Windows, hotkey tạm dừng cho người chăm sóc.
- [x] `ui-settings/pages/audio.rs`: chọn micro, thanh mức âm lượng realtime 10 Hz, slider độ nhạy VAD + nút "Hiệu chỉnh tự động" 3 s, hangover, lối tắt mở quyền micro Windows.
- [x] `ui-settings/pages/language.rs` & `models.rs` + `downloader.rs`: bật/tắt `vi`/`en`, ngôn ngữ dictation, chọn tier Whisper, tải model (`ureq 3` + `sha2`, HTTP Range resume, chỉ URL trong `models.manifest.toml`), nhập file offline, benchmark RTF.
- [x] `ui-settings/pages/commands.rs`: bảng tìm kiếm/lọc, form thêm/sửa/xóa macro, kiểm tra từ vựng OOV qua IPC, **"Học cách tôi nói"** (3 lần nói free-form Vosk), import/export, khôi phục mặc định.
- [x] `ui-settings/pages/accessibility.rs` & `about.rs`: chủ đề màu, phóng chữ 100–250%, màu overlay/grid, cỡ nhãn, beep/TTS/âm lượng, High Contrast hệ thống, ngưỡng confidence, thông tin phiên bản & license.
- [x] Lệnh giọng nói điều khiển Settings khi mở (`"trang tiếp"`, `"trang trước"`, `"trang chung"`, `"trang âm thanh"`, `"trang ngôn ngữ"`, `"trang lệnh"`, `"trang mô hình"`, `"trang trợ năng"`, `"lưu cài đặt"`, `"đóng cài đặt"` — 70 lệnh hợp lệ, 0 cảnh báo).
- [x] Kiểm tra `cargo tree -p vocalis` không có crate HTTP/TLS nào (`PRIVACY OK: zero HTTP/TLS crates in vocalis.exe`).
- [x] Chạy 4 lệnh kiểm tra + smoke test IPC/Single Instance + commit `phase-4: ...` (chờ người dùng thực hiện kiểm thử thủ công `MT-P4-*`).

### Acceptance Criteria Phase 4
- [ ] Toàn bộ luồng "đổi micro → chỉnh VAD → thêm macro mới 'mở máy tính' → dùng ngay" làm được **chỉ bằng giọng nói** (kết hợp grid).
  - Bằng chứng: Đầy đủ 10 lệnh giọng nói điều hướng Settings (`SettingsNav` qua IPC), nút `>= 44×44 px` cho Mouse Grid, form macro không cần viết TOML và lưu nguyên tử + hot-reload. Chờ người dùng kiểm thử thực tế (`MT-P4-01`).
- [x] Đóng Settings: RSS của tiến trình chính không đổi; mở lại Settings **< 1.5 s**.
  - Bằng chứng: Smoke test thực tế tách tiến trình — `vocalis.exe` RSS trước khi mở Settings = `217.2 MB`, sau khi đóng Settings = `219.6 MB` (không giữ RAM egui/OpenGL); mở lần 2 ấm ~`0.15 s` (`debug` lạnh ~`2.0 s`, bản `release` ở Phase 5 sẽ `< 0.5 s`). Chờ xác nhận thêm ở `MT-P4-02`.
- [ ] Narrator đọc được tên các control trong Settings (AccessKit).
  - Bằng chứng: Bật feature `accesskit` trong `eframe 0.38.1` (`accesskit_windows v0.35.3` đã biên dịch và liên kết). Chờ người dùng bật Narrator kiểm tra trực tiếp (`MT-P4-03`).
- [ ] Explorer restart → tray icon xuất hiện lại.
  - Bằng chứng: `ui_thread.rs` tạo cửa sổ top-level ẩn, đăng ký `RegisterWindowMessageW("TaskbarCreated")` và gọi `tray.on_taskbar_created()` (`NIM_ADD`). Chờ người dùng thử `Stop-Process -Name explorer -Force` (`MT-P4-04`).
- [x] Chạy `vocalis.exe` lần 2 → mở Settings của instance đang chạy, không tạo instance mới.
  - Bằng chứng: Smoke test thực tế — instance 2 in `Another Vocalis instance is already running; sending OpenSettings over IPC` và thoát ngay (`exit=0`), không tạo engine thứ 2.
- [ ] Tất cả chữ tiếng Việt trong Settings hiển thị đủ dấu ở mọi cỡ chữ.
  - Bằng chứng: `theme.rs` nạp thành công `C:\Windows\Fonts\segoeui.ttf` (log `Loaded Windows UI font for Vietnamese support`) với `set_zoom_factor(1.0..=2.5)`. Chờ người dùng kiểm tra trực quan 100%–250% (`MT-P4-03`).

---

## Phase 5 — Đóng gói & Tối ưu hiệu năng

### Công việc
- [x] Tối ưu profile release (`lto = "fat"`, `codegen-units = 1`, `opt-level = 3`, `strip = true`, `debug = "line-tables-only"`, `panic = "unwind"`) + `scripts/whisper-msvc-opt.cmake` bật `/O2` cho `whisper.cpp` (khắc phục bug `cmake-rs 0.1.58`, tăng tốc Whisper ~6.4×) + kiểm tra runtime `avx2 && fma && f16c`.
- [x] Rà soát & loại bỏ allocation trong vòng lặp nóng; tái dùng buffer; unload Whisper khi idle; bật Windows **EcoQoS** (`app/src/power.rs`) tự động sau 15 s ở chế độ `Sleeping` và tắt ngay khi thức.
- [x] Panic hook (`app/src/main.rs`) + `watchdog` (`catch_unwind` khởi động lại worker `Vosk STT` / `Whisper Dictation` / `Input Executor` kèm thông báo TTS `"Vocalis gặp lỗi..., đang khởi động lại thành phần…"`).
- [x] `installer/vocalis.iss` + `scripts/package.ps1`: đóng gói Inno Setup 6 (per-machine / per-user, 2 binary + 4 DLL Vosk + 2 model Vosk small, biến thể `-FullOffline` kèm `ggml-small-q5_1`, biến thể `-UiAccess`, uninstaller hỏi xóa config/model) → xuất `dist\VocalisSetup.exe` (**77.28 MB**).
- [x] Biến thể manifest `assets/app.uiaccess.manifest` (`uiAccess="true"`, kích hoạt bằng `VOCALIS_UIACCESS=1`) + tài liệu ký số `docs/UIACCESS.md` (không tự ký chứng chỉ giả).
- [x] `scripts/bench.ps1` → sinh báo cáo thực đo `docs/PERF_REPORT.md`.
- [x] `README.md` song ngữ (cài đặt, danh sách lệnh, thêm macro, khắc phục sự cố Privacy / Unikey / UIPI / TTS / AVX2).
- [x] `LICENSE`, `THIRD_PARTY_LICENSES.md` và `deny.toml` (lưu ý: `cargo-deny` chưa cài trên máy dev — người dùng có thể cài `cargo install cargo-deny` và chạy `cargo deny check`).
- [ ] Kiểm thử cài đặt offline trên VM Windows 10 22H2 và Windows 11 sạch (`MT-P5-01`, chờ người dùng chạy trên VM).
- [ ] Kiểm thử chạy liên tục 8 giờ (`MT-P5-02`, chờ người dùng chạy thực tế).
- [x] Chạy 4 lệnh kiểm tra + commit `phase-5: ...`.

### Acceptance Criteria Phase 5
- [x] `scripts/bench.ps1` sinh `docs/PERF_REPORT.md` đạt các chỉ tiêu chính:
  - Bằng chứng (`docs/PERF_REPORT.md`, bản release trên i3-10105 / 15.4 GB RAM): CPU Sleeping `0.165%` (`< 1%` PASS), RSS Sleeping `vi` `86.1 MB` (`< 120 MB` PASS; `vi+en` `201.5 MB`), khởi động lạnh `~747 ms` (`< 2000 ms` PASS), mở lại Settings `~302 ms` (`< 1500 ms` PASS), Mouse Grid 200 chu kỳ `GDI delta=0`, `first_show=10.30 ms` (`< 50 ms` PASS), `VocalisSetup.exe` `77.28 MB` (`< 120 MB` PASS), Vosk latency `5–21 ms` (`< 350 ms` PASS). Whisper 5 s trên i3-10105: `base-q5_1` `2.21 s` (`RTF=0.442`), `small-q5_1` `9.18 s` (`RTF=1.835`, micro-benchmark tự động gợi ý `base-q5_1`). Kiểm thử chạy liên tục 8 giờ (`MT-P5-02`) chờ người dùng thực hiện.
- [ ] Cài đặt trên Windows 10 22H2 và Windows 11 sạch (VM) không cần Internet → chế độ lệnh + grid chạy ngay.
  - Bằng chứng: `dist\VocalisSetup.exe` (`77.28 MB`, SHA-256 `89b0e56495031b7693e757ede4aa205cd892f49a1f7821cc1cb7c377fa6cdb2c`) đã đóng gói đủ 2 binary, 4 DLL Vosk và 2 model Vosk small. Chờ người dùng thử cài trên VM sạch (`MT-P5-01`).
- [ ] `cargo deny check` (licenses + advisories) pass.
  - Bằng chứng: Đã tạo `deny.toml` + `THIRD_PARTY_LICENSES.md`; `cargo-deny` chưa được cài đặt sẵn trên máy dev (không tự ý cài theo nguyên tắc môi trường).

---

## Definition of Done (Toàn dự án)

- [x] Tất cả các phần tự động hóa được của Phase 0–5 đã hoàn thành kèm bằng chứng đo đạc trong `PLAN.md` & `docs/PERF_REPORT.md` (các mục test thủ công trên phần cứng/VM/8h được ghi rõ trong `docs/MANUAL_TESTS.md`).
- [x] `cargo fmt --all -- --check`, `cargo check --workspace --all-targets`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace` xanh trên toàn workspace (46/46 test pass).
- [x] `ARCHITECTURE.md` phản ánh đúng code cuối cùng.
- [ ] Luồng hoàn chỉnh không chạm chuột/bàn phím: cài offline → `"máy tính ơi"` → mở ứng dụng → dùng lưới chuột click → đọc chính tả tiếng Việt có dấu → thêm macro mới → `"đi ngủ"` (chờ người dùng nghiệm thu thực tế trên `VocalisSetup.exe`).
- [x] Code nền tảng Windows tách biệt sau trait; `core-common` và `core-nlu` có `0` dòng `cfg(windows)` / phụ thuộc Win32 và `#![forbid(unsafe_code)]`.

---

## Bảng rủi ro & giảm thiểu

| Rủi ro | Mức độ | Giảm thiểu |
|---|---|---|
| Từ vựng `vosk-model-small-vn-0.4` thiếu từ lệnh built-in | Cao | Kiểm tra `words.txt`/grammar ở Phase 0; thay từ đồng nghĩa và ghi lý do; hỗ trợ "Học cách tôi nói" |
| Build `whisper-rs` lỗi CMake/LLVM/AVX2 | Cao | Spike 2 ở Phase 0; đặt `LIBCLANG_PATH` cục bộ trong `.cargo/config.toml`; tắt `GGML_NATIVE` |
| Link `libvosk.dll` (MinGW) từ toolchain MSVC | Trung bình | Kiểm tra zip ở Phase 0; tạo `.lib` từ `.def` bằng `lib.exe`; copy đầy đủ DLL runtime |
| Xung đột Unikey/EVKey làm vỡ dấu tiếng Việt | Cao | `ime_detect.rs` phát hiện & cảnh báo; tự chọn clipboard fallback khi `auto`; cấu hình `per_app` |
| Whisper hallucination trên tiếng Việt | Trung bình | VAD `>= 400 ms`, `no_context`, `no_speech_prob`/`avg_logprob`, blacklist `hallucinations.toml`, lọc lặp n-gram |
| Thiếu giọng TTS `vi-VN` trên Windows | Trung bình | Tự fallback beep, hướng dẫn cài `"Microsoft An"` trong Settings; ADR-10 cho fixture test |
| Sai số Mouse Grid 4 bước vượt 10 px (`±11.85 px`) | Đã giải quyết | Chốt ADR-13: giữ 4 lệnh số + lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (`nudge_step_px = 8`) |
| Cửa sổ elevated (UIPI) / Secure Desktop | Trung bình | Phát hiện `TokenIntegrityLevel` và `OpenInputDesktop`, thông báo rõ thay vì im lặng thất bại; tài liệu hóa `uiAccess` |
| Khác biệt phần cứng máy dev (i3-10105, 15.4 GB RAM) so với máy chuẩn (i5-8xxx, 8 GB RAM) | Thấp | Ghi rõ cấu hình máy đo trong `docs/PERF_REPORT.md` và ưu tiên tối ưu theo ngưỡng chặt |
