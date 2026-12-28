# Third-Party Software & Model Licenses

Vocalis sử dụng các thư viện mã nguồn mở và mô hình nhận dạng giọng nói sau:

## 1. Speech Recognition Engines & Runtime Libraries

| Thành phần | Giấy phép | Nguồn |
|---|---|---|
| **Vosk API / `libvosk.dll` (v0.3.45)** & Kaldi | Apache-2.0 | https://github.com/alphacep/vosk-api |
| **MinGW-w64 Runtime DLLs** (`libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll`) | GPL-3.0 với GCC Runtime Library Exception 3.1 / MIT-like (winpthreads) | Đi kèm gói phát hành `vosk-win64-0.3.45.zip` |
| **whisper.cpp** (liên kết qua `whisper-rs`) | MIT | https://github.com/ggml-org/whisper.cpp |

## 2. Speech Models

| Model | Ngôn ngữ | Giấy phép | Nguồn |
|---|---|---|---|
| `vosk-model-small-vn-0.4` | Tiếng Việt | Apache-2.0 | https://alphacephei.com/vosk/models |
| `vosk-model-small-en-us-0.15` | English | Apache-2.0 | https://alphacephei.com/vosk/models |
| `ggml-base-q5_1.bin` (OpenAI Whisper base) | Đa ngữ | MIT | https://huggingface.co/ggerganov/whisper.cpp |
| `ggml-small-q5_1.bin` (OpenAI Whisper small) | Đa ngữ | MIT | https://huggingface.co/ggerganov/whisper.cpp |
| PhoWhisper-small *(tùy chọn người dùng tự nhập)* | Tiếng Việt | BSD-3-Clause (VinAI Research) | https://github.com/VinAIResearch/PhoWhisper |

## 3. Direct Rust Crate Dependencies

| Crate | Giấy phép |
|---|---|
| `windows`, `windows-core` | MIT OR Apache-2.0 |
| `cpal` | Apache-2.0 |
| `rtrb` | MIT OR Apache-2.0 |
| `rubato` | MIT |
| `earshot` | MIT OR Apache-2.0 |
| `vosk` | MIT OR Apache-2.0 |
| `whisper-rs` | Unlicense |
| `crossbeam-channel` | MIT OR Apache-2.0 |
| `serde`, `serde_json`, `toml` | MIT OR Apache-2.0 |
| `notify`, `notify-debouncer-mini` | CC0-1.0 OR Artistic-2.0 / MIT OR Apache-2.0 |
| `directories` | MIT OR Apache-2.0 |
| `unicode-normalization` | MIT OR Apache-2.0 |
| `strsim` | MIT |
| `tracing`, `tracing-subscriber`, `tracing-appender` | MIT |
| `thiserror`, `anyhow`, `clap` | MIT OR Apache-2.0 |
| `interprocess` | MIT OR Apache-2.0 |
| `eframe`, `egui`, `accesskit` | MIT OR Apache-2.0 |
| `ureq` *(chỉ trong `vocalis-settings.exe`)* | MIT OR Apache-2.0 |
| `sha2` *(chỉ trong `vocalis-settings.exe`)* | MIT OR Apache-2.0 |
| `hound`, `insta` *(dev/CLI)* | Apache-2.0 |

> Kiểm tra giấy phép tự động được cấu hình trong [deny.toml](file:///C:/dev/vocalis/deny.toml) (`cargo deny check`).
