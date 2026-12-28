# Kiến trúc hệ thống Vocalis

> **Trạng thái tài liệu:** Đã được người dùng xác nhận (2026-12-27), sẵn sàng triển khai Phase 0.
> **Thư mục dự án:** `C:\dev\vocalis`
> **Cập nhật lần cuối:** 2026-12-27.
> **Mục tiêu nền tảng:** Windows 10/11 (x86_64-pc-windows-msvc), Rust edition 2024, 100% offline ở runtime.

---

## 1. Tổng quan & sứ mệnh

**Vocalis** là phần mềm điều khiển máy tính hoàn toàn bằng giọng nói, chạy **100% offline**, hỗ trợ **song ngữ Việt–Anh**, thiết kế chuyên biệt cho **Assistive Technology (AT)** bằng Rust trên Windows 10/11.

- **Người dùng chính:** người khuyết tật vận động tay (không dùng được chuột/bàn phím hoặc dùng rất hạn chế).
- **Người dùng phụ:** người nói yếu, nói ngọng, phát âm không chuẩn, người thị lực kém (cần độ tương phản cao, chữ phóng lớn).

### Nguyên tắc thiết kế AT bắt buộc

1. **Mọi thao tác bằng giọng nói:** Kể cả mở cài đặt, đổi micro, chỉnh độ nhạy VAD, thêm macro hay thoát app đều thực hiện được bằng giọng nói (kết hợp Mouse Grid). Chuột/bàn phím chỉ là phương án phụ.
2. **Xác nhận lệnh nguy hiểm:** Các thao tác gây hậu quả (`Alt+F4`, tắt máy, xóa, hoặc lệnh gắn `dangerous = true`) bắt buộc hỏi xác nhận bằng giọng nói (`"đồng ý"`/`"yes"`), hết thời gian chờ tự hủy.
3. **Không bao giờ để người dùng "kẹt":** Luôn có lệnh khẩn cấp toàn cục (`"dừng lại"`/`"stop"`, `"hủy"`/`"cancel"`, `"nhả phím"`/`"release keys"`) ở mọi chế độ trừ `Paused`.
4. **Phản hồi đa giác quan:** Kết hợp **màu + biểu tượng + chữ + âm thanh** (beep/TTS). Không truyền đạt trạng thái chỉ bằng màu.
5. **Chạy tốt trên CPU tầm trung, không GPU rời:** Mục tiêu chuẩn Intel Core i5 thế hệ 8 / Ryzen 5 3500U, 8 GB RAM.
6. **Offline & riêng tư:** Runtime của engine không mở kết nối mạng, không telemetry, không lưu âm thanh của người dùng (trừ khi bật cờ debug rõ ràng `--record-debug`).

---

## 2. Yêu cầu phi chức năng

Các mục tiêu chuẩn (đo trên cấu hình chuẩn i5-8xxx / 8 GB RAM, không GPU rời; máy phát triển hiện tại là Intel Core i3-10105, 4 lõi/8 luồng, có AVX2, 15.4 GB RAM — dùng làm tham chiếu gần tương đương):

| Chỉ số | Mục tiêu Phase 5 | Cách đo |
|---|---|---|
| CPU trung bình – `Sleeping`, phòng yên tĩnh | < 1% | `Get-Counter '\Process(vocalis)\% Processor Time'` (60 s) |
| CPU trung bình – `Command`, nói lệnh liên tục | < 8% | `Get-Counter` |
| RSS – `Sleeping` / `Command` (chưa load Whisper) | < 120 MB | `Get-Process vocalis \| Select WorkingSet64` |
| RSS – `Dictation` với `small-q5_1` | < 500 MB | `Get-Process vocalis \| Select WorkingSet64` |
| Độ trễ lệnh (hết tiếng nói → hành động) | p50 < 350 ms, p95 < 600 ms | Log timestamp pipeline |
| Độ trễ dictation (hết cụm 5 s → text xuất hiện) | `small`: < 2.5 s; `base`: < 1.0 s | Log timestamp + benchmark |
| Khởi động lạnh tới `Sleeping` sẵn sàng | < 2 s | Log timestamp từ `main()` |
| Kích thước bộ cài (không kèm Whisper) | < 120 MB | Dung lượng file installer |
| Chạy liên tục 8 giờ | RAM tăng < 10%, không rò handle/GDI | Giám sát định kỳ |

---

## 3. Cấu trúc workspace

### 3.1. Cây thư mục

```text
vocalis/
├── Cargo.toml                    # [workspace], [workspace.dependencies], [workspace.lints], [profile.*]
├── rust-toolchain.toml           # ghim bản stable cụ thể ở Phase 0 (MSRV >= 1.85)
├── ARCHITECTURE.md
├── PLAN.md
├── README.md
├── LICENSE
├── THIRD_PARTY_LICENSES.md       # Vosk (Apache-2.0), whisper.cpp (MIT), model licenses
├── docs/
│   ├── MANUAL_TESTS.md
│   ├── UIACCESS.md               # Phase 5
│   └── PERF_REPORT.md            # Phase 5
├── .cargo/config.toml            # đường dẫn link libvosk, LIBCLANG_PATH trong [env]
├── assets/
│   ├── icons/                    # tray .ico (sleep/listen/command/dictation/paused), app.ico
│   ├── commands.default.toml     # lệnh built-in song ngữ (nhúng bằng include_str!)
│   ├── settings.default.toml
│   ├── hallucinations.default.toml
│   ├── models.manifest.toml      # tên, URL, size, sha256, license
│   └── app.manifest              # DPI PerMonitorV2, biến thể asInvoker / uiAccess
├── third_party/
│   └── vosk/                     # libvosk.dll, libvosk.lib + DLL runtime (gitignored)
├── scripts/
│   ├── fetch-deps.ps1            # tải vosk-win64 + 2 model Vosk small, kiểm tra SHA-256
│   ├── gen-fixtures.ps1          # sinh WAV fixture bằng TTS Windows
│   ├── bench.ps1                 # đo hiệu năng Phase 5
│   └── package.ps1               # build release + Inno Setup
├── installer/
│   └── vocalis.iss
├── crates/
│   ├── core-common/              # #![forbid(unsafe_code)]
│   │   └── src/{lib.rs, config.rs, events.rs, mode.rs, paths.rs, error.rs, ipc.rs}
│   ├── core-audio/
│   │   └── src/{lib.rs, capture.rs, device.rs, resample.rs, vad/{mod.rs, energy.rs, earshot.rs, silero.rs}, segmenter.rs, supervisor.rs}
│   ├── core-stt/
│   │   └── src/{lib.rs, traits.rs, vosk_cmd.rs, whisper_dict.rs, arbitration.rs, hallucination.rs, models.rs, bench.rs}
│   ├── core-nlu/                 # #![forbid(unsafe_code)] — thuần, không phụ thuộc Win32/audio/STT
│   │   └── src/{lib.rs, grammar.rs, matcher.rs, numbers_vi.rs, numbers_en.rs, normalize.rs, dictation_post.rs, slots.rs}
│   ├── core-input/
│   │   └── src/{lib.rs, traits.rs, action.rs, executor.rs, win/{sendinput.rs, unicode_text.rs, clipboard.rs, keys.rs, launch.rs, uipi.rs, ime_detect.rs}}
│   ├── ui-overlay/               # Win32: status bar, mouse grid, tray, feedback (beep/TTS)
│   │   └── src/{lib.rs, ui_thread.rs, status_bar.rs, grid/{mod.rs, model.rs, render.rs}, tray.rs, dpi.rs, monitors.rs, feedback/{beep.rs, tts.rs}, raii.rs}
│   └── ui-settings/              # bin: vocalis-settings.exe (eframe/egui, process riêng)
│       └── src/{main.rs, app.rs, pages/{general.rs, audio.rs, language.rs, commands.rs, models.rs, accessibility.rs, about.rs}, ipc_client.rs, theme.rs, downloader.rs}
├── app/                          # bin: vocalis.exe — composition root
│   ├── build.rs                  # nhúng manifest + icon, link libvosk, copy DLL runtime
│   └── src/{main.rs, orchestrator.rs, router.rs, state_machine.rs, ipc_server.rs, single_instance.rs, autostart.rs}
└── tests/fixtures/               # WAV ngắn cho kiểm thử tích hợp
```

### 3.2. Sơ đồ phụ thuộc giữa các crate

```mermaid
flowchart TD
    APP["app (vocalis.exe)"]
    UISET["ui-settings (vocalis-settings.exe)"]
    UIOV["ui-overlay"]
    INPUT["core-input"]
    STT["core-stt"]
    AUDIO["core-audio"]
    NLU["core-nlu"]
    COMMON["core-common"]

    APP --> UIOV
    APP --> INPUT
    APP --> STT
    APP --> AUDIO
    APP --> NLU
    APP --> COMMON

    UISET --> COMMON
    UISET --> NLU

    UIOV --> COMMON
    INPUT --> COMMON
    STT --> COMMON
    AUDIO --> COMMON
    NLU --> COMMON
```

### 3.3. Quy tắc phụ thuộc & `unsafe`

- `core-common` là nền móng: mọi crate đều được phép phụ thuộc vào nó; nó không phụ thuộc crate nội bộ nào.
- `core-nlu` thuần logic, **không** phụ thuộc `core-audio`, `core-stt` hay Win32 (biên dịch và test được trên Linux/macOS).
- `ui-overlay` và `core-input` **không** phụ thuộc `core-stt`.
- `ui-settings` chạy thành tiến trình riêng, chỉ phụ thuộc `core-common` (và `core-nlu` để validate phrase/combo trực tiếp trên UI).
- Chỉ `app` biết toàn bộ các crate để lắp ghép (composition root).
- **Chính sách `unsafe`:**
  - `#![forbid(unsafe_code)]` ở `core-common` và `core-nlu`.
  - `#![deny(unsafe_op_in_unsafe_fn)]` ở mọi crate còn lại.
  - Mọi khối `unsafe` bắt buộc có comment `// SAFETY:` giải thích bất biến đảm bảo an toàn bộ nhớ/handle/thread.

---

## 4. Data flow & mô hình threading

Toàn bộ hệ thống dùng **OS thread + channel blocking (`crossbeam-channel`)**, không dùng `tokio`/async runtime và không busy-wait ở bất kỳ luồng nào.

```mermaid
flowchart LR
    MIC["Micro (WASAPI)"] --> CB["cpal callback (realtime, no alloc, no lock)"]
    CB -->|"rtrb SPSC f32"| DSP["DSP/VAD thread (downmix, resample 16k, energy gate, VAD, segmenter)"]
    DSP -->|"AudioEvent: SpeechStart, Frames, SpeechEnd"| STTC["Command STT thread (Vosk vi + en, grammar)"]
    DSP -->|"Utterance Vec i16 (Dictation)"| STTD["Dictation STT thread (Whisper, lazy-load)"]
    STTC -->|"SttEvent: Partial, Final + conf"| RT["Router + State Machine (app thread)"]
    STTD -->|"SttEvent: DictationText"| RT
    RT -->|"Action"| EXE["Input Executor thread (SendInput, Clipboard, Launch)"]
    RT -->|"UiCmd + PostMessage WM_APP_WAKE"| UI["Win32 UI thread (status bar, grid, tray, beep/TTS)"]
    UI -->|"UiEvent: tray, grid geometry"| RT
    SET["vocalis-settings.exe (egui, process riêng)"] <-->|"named pipe JSON lines"| IPC["IPC server thread"]
    IPC <--> RT
    CFG["settings.toml / commands.toml"] -->|"notify watcher (debounce 300ms)"| RT
    RT -->|"feedback_playing (AtomicBool)"| DSP
```

### Bảng phân bổ thread

| Thread | Sở hữu gì | Input | Output | Cơ chế chặn | Ưu tiên |
|---|---|---|---|---|---|
| `cpal` audio callback | Producer của `rtrb` | Buffer driver WASAPI | Ghi mẫu `f32` vào `rtrb`; nếu đầy tăng `dropped_frames` (atomic) | Callback realtime (không alloc, không lock, không log) | OS Audio thread |
| `dsp-vad` | Consumer `rtrb`, resampler, energy gate, VAD, segmenter | `rtrb` + cờ `feedback_playing` | `AudioEvent` tới Command STT, Dictation STT, Router (level 10 Hz khi cần) | Sleep/block theo chunk khung hoặc channel timeout ngắn | MMCSS `AvSetMmThreadCharacteristicsW("Audio")` (hoặc `"Pro Audio"`) |
| `stt-cmd` | 2 model Vosk (`vi`, `en`) + recognizer hiện tại | `AudioEvent` + lệnh đổi grammar/ngôn ngữ | `SttEvent::Partial`, `SttEvent::Final` | `crossbeam_channel::select!` | `BELOW_NORMAL` |
| `stt-dict` | Model Whisper (lazy-load), bộ lọc hallucination | Hàng đợi **bounded(3)** utterance | `SttEvent::DictationText` hoặc thông báo quá tải | `recv()` blocking | `NORMAL` (Whisper dùng `min(số lõi vật lý, 4)` worker threads) |
| `router` | `ModeState`, lịch sử lệnh cuối, undo dictation | Mọi event qua `RouterEvent` | `Action`, `UiCmd`, `SttCmd`, `FeedbackCmd`, phản hồi IPC | `crossbeam_channel::select!` | `BELOW_NORMAL` |
| `input-exec` | `ModifierGuard`, clipboard state, foreground probe | Hàng đợi `Action` tuần tự | `ExecResult` về `router` | `recv()` blocking | `BELOW_NORMAL` |
| `ui-win32` | Message-only window, Status Bar, Mouse Grid, Tray, Beeper, TTS | Hàng đợi `UiCmd` + `PostMessageW(hwnd_msg, WM_APP_WAKE)` | `UiEvent` về `router` | `GetMessageW` loop | `NORMAL` (UI) |
| `ipc-server` | Named pipe listener | JSON lines từ Settings / instance thứ 2 | `RouterEvent::IpcReq` & trả JSON lines | Blocking pipe I/O | `BELOW_NORMAL` |
| `cfg-watcher` | `notify` debouncer (300 ms) | Sự kiện FS trên `%APPDATA%\Vocalis` | `RouterEvent::ConfigChanged` | Blocking event channel | `BELOW_NORMAL` |
| `watchdog` | Giám sát heartbeat & panic các worker | Kênh báo lỗi/panic | Khởi động lại thread pipeline lỗi + báo TTS | `recv_timeout()` | `BELOW_NORMAL` |

### Hợp đồng chống tự nghe chính mình (Half-duplex)

- Khi phát beep hoặc TTS, UI thread bật `feedback_playing: AtomicBool = true`.
- Sau khi phát xong, lưu `feedback_mute_until: AtomicU64` (mốc `Instant` quy đổi monotonic ms + **150 ms đuôi**).
- Thread `dsp-vad` bỏ qua khung âm thanh (hoặc reset buffer tiền xử lý) trong khoảng thời gian bị mute để tránh TTS tự kích hoạt wake word hoặc lệnh.

---

## 5. Kiểu dữ liệu lõi (Phác thảo)

> **Lưu ý:** Đây là phác thảo thiết kế trong `core-common` để khóa hợp đồng giữa các crate; tên trường và derive cụ thể có thể tinh chỉnh khi triển khai.

```rust
/// Ngôn ngữ lệnh / dictation đang dùng.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Lang {
    Vi,
    En,
}

/// Trạng thái chế độ hoạt động (do Router độc quyền sở hữu).
#[derive(Debug, Clone)]
pub enum Mode {
    Sleeping,
    Command,
    Dictation,
    Grid,
    Confirm {
        pending: PendingCommand,
        deadline: std::time::Instant,
    },
    Paused,
}

/// Sự kiện từ tầng audio/DSP gửi đi.
#[derive(Debug, Clone)]
pub enum AudioEvent {
    SpeechStart { t: std::time::Instant },
    Frames(std::sync::Arc<[i16]>),
    SpeechEnd {
        t: std::time::Instant,
        utterance: std::sync::Arc<[i16]>,
    },
    Level(f32), // RMS chuẩn hóa 0.0..=1.0, gửi ~10 Hz khi Settings mở trang Audio
    Fault(AudioFault),
}

#[derive(Debug, Clone)]
pub struct WordConf {
    pub word: String,
    pub conf: f32,
}

/// Sự kiện từ engine STT gửi về Router.
#[derive(Debug, Clone)]
pub enum SttEvent {
    Partial {
        lang: Lang,
        text: String,
    },
    Final {
        lang: Lang,
        text: String,
        words: Vec<WordConf>,
        mean_conf: f32,
        t_end: std::time::Instant,
    },
    DictationText {
        text: String,
        no_speech_prob: f32,
        avg_logprob: f32,
    },
    DictationQueueFull,
    Error {
        engine: &'static str,
        message: String,
    },
}

/// Lệnh từ Router gửi xuống UI thread (Win32).
#[derive(Debug, Clone)]
pub enum UiCmd {
    SetMode { mode: ModeSummary, lang: Lang },
    SetPartial(String),
    SetLastCommand(String),
    SetMicStatus(MicStatus),
    ShowGrid(GridRenderState),
    HideGrid,
    MoveStatusBar(OverlayPosition),
    PlayBeep(BeepKind),
    Speak { text: String, lang: Lang },
    ShowToast { title: String, message: String },
    ApplyConfig(OverlayConfigSnapshot),
    Quit,
}

/// Sự kiện từ UI thread gửi ngược về Router.
#[derive(Debug, Clone)]
pub enum UiEvent {
    TrayAction(TrayAction),
    GridGeometryChanged(MonitorInfo),
    DisplayChanged,
    PowerResumed,
    SessionLocked(bool),
    CaretakerHotkeyPressed,
}

/// Union mọi sự kiện hội tụ vào vòng lặp select! của Router.
#[derive(Debug)]
pub enum RouterEvent {
    Audio(AudioEvent),
    Stt(SttEvent),
    Ui(UiEvent),
    ExecDone(ExecOutcome),
    ConfigReloaded(ConfigBundle),
    ConfigError(String),
    IpcRequest(IpcEnvelope),
    Tick, // kiểm tra timeout Sleeping / Confirm / unload Whisper
}

/// Hành động thực thi tương ứng đặc tả commands.toml (mục 6.2).
#[derive(Debug, Clone)]
pub enum Action {
    Click { button: MouseButton, count: u8 },
    MouseDown { button: MouseButton },
    MouseUp { button: MouseButton },
    Move { x: i32, y: i32, relative: bool },
    DragMark,
    DragDrop,
    Scroll { direction: ScrollDir, amount: i32 },
    Key { combo: KeyCombo },
    KeyHold { key: KeyCode },
    KeyRelease { key: KeyCode },
    Type { text: String },
    Launch {
        target: String,
        args: Vec<String>,
        working_dir: Option<String>,
    },
    Mode { to: TargetMode },
    Language { to: LangChoice },
    Grid { op: GridOp },
    Repeat { times: u8 },
    Delay { ms: u32 },
    Sequence { steps: Vec<Action> },
    Builtin { name: BuiltinCmd },
}
```

---

## 6. Trait trừu tượng nền tảng

Mọi phụ thuộc OS (hiện tại là `#[cfg(windows)]`) nằm sau trait để tương lai có thể bổ sung Linux (X11/Wayland, AT-SPI, uinput, PipeWire/PulseAudio).

```rust
// Phác thảo chữ ký chính — chi tiết Error/Result hoàn thiện trong từng crate.

pub trait DeviceEnumerator: Send + Sync {
    fn list_input_devices(&self) -> Result<Vec<AudioDeviceInfo>, AudioError>;
    fn default_input_device(&self) -> Result<Option<AudioDeviceInfo>, AudioError>;
}

pub trait AudioSource: Send {
    fn start(&mut self) -> Result<(), AudioError>;
    fn stop(&mut self) -> Result<(), AudioError>;
    fn sample_rate(&self) -> u32;
    fn channels(&self) -> u16;
}

pub trait Vad: Send {
    /// Nhận khung 10/20/30 ms @ 16 kHz mono i16; trả xác suất/quyết định có tiếng nói.
    fn is_speech(&mut self, frame_i16: &[i16]) -> Result<bool, AudioError>;
    fn set_sensitivity(&mut self, sensitivity: u8); // 0..=100
    fn reset(&mut self);
}

pub trait CommandRecognizer: Send {
    fn accept_frames(&mut self, pcm_i16: &[i16]) -> Result<Option<PartialResult>, SttError>;
    fn partial(&mut self) -> Option<String>;
    fn final_result(&mut self) -> Result<FinalResult, SttError>;
    fn set_grammar(&mut self, phrases: &[String]) -> Result<Vec<String>, SttError>; // trả từ OOV nếu phát hiện
    fn reset(&mut self);
}

pub trait DictationEngine: Send {
    fn load(&mut self) -> Result<(), SttError>;
    fn unload(&mut self);
    fn is_loaded(&self) -> bool;
    fn transcribe(&mut self, pcm_i16: &[i16], lang: LangChoice) -> Result<DictationResult, SttError>;
}

pub trait SttEngine: Send + Sync {
    fn create_command_recognizer(&self, lang: Lang) -> Result<Box<dyn CommandRecognizer>, SttError>;
    fn create_dictation_engine(&self) -> Result<Box<dyn DictationEngine>, SttError>;
}

pub trait MouseBackend: Send {
    fn move_abs_virtual(&mut self, x_px: i32, y_px: i32) -> Result<(), InputError>;
    fn move_rel(&mut self, dx: i32, dy: i32) -> Result<(), InputError>;
    fn button(&mut self, button: MouseButton, down: bool) -> Result<(), InputError>;
    fn scroll(&mut self, direction: ScrollDir, amount: i32) -> Result<(), InputError>;
}

pub trait KeyboardBackend: Send {
    fn send_key(&mut self, key: KeyCode, down: bool, use_scancode: bool) -> Result<(), InputError>;
    fn release_all_modifiers(&mut self) -> Result<(), InputError>;
}

pub trait TextInjector: Send {
    fn inject(&mut self, text_nfc: &str, strategy: InjectStrategy) -> Result<usize, InputError>; // trả số UTF-16 unit đã gửi
}

pub trait ClipboardAccess: Send {
    fn get_unicode_text(&mut self) -> Result<Option<String>, InputError>;
    fn set_unicode_text_excluded(&mut self, text: &str) -> Result<(), InputError>;
}

pub trait AppLauncher: Send + Sync {
    fn launch(&self, target: &str, args: &[String], working_dir: Option<&str>) -> Result<(), InputError>;
}

pub trait ForegroundProbe: Send + Sync {
    fn inspect(&self) -> Result<ForegroundInfo, InputError>; // hwnd, exe_name, integrity_level, is_secure_desktop
}

pub trait ImeDetector: Send + Sync {
    fn detect_active_ime(&self) -> Option<String>; // UniKeyNT.exe, EVKey64.exe, ...
}

pub trait FeedbackSink: Send {
    fn play_beep(&mut self, kind: BeepKind);
    fn speak(&mut self, text: &str, lang: Lang);
    fn is_playing(&self) -> bool;
}

pub trait OverlayHandle: Send + Sync {
    fn send(&self, cmd: UiCmd) -> Result<(), UiError>;
}

pub trait Autostart: Send + Sync {
    fn is_enabled(&self) -> Result<bool, CommonError>;
    fn set_enabled(&self, enabled: bool) -> Result<(), CommonError>;
}

pub trait SingleInstance: Send {
    fn is_primary(&self) -> bool;
}
```

### Bảng ánh xạ trait → crate → hiện thực

| Trait | Crate | Hiện thực Windows (`#[cfg(windows)]`) | Định hướng mở rộng Linux |
|---|---|---|---|
| `DeviceEnumerator`, `AudioSource` | `core-audio` | `cpal` (WASAPI shared mode) | `cpal` (PipeWire / PulseAudio / ALSA) |
| `Vad` | `core-audio` | `earshot` (mặc định) / `webrtc-vad` / `silero` (`ort`) | Tương tự (pure Rust / ONNX) |
| `CommandRecognizer`, `DictationEngine`, `SttEngine` | `core-stt` | `vosk` (`libvosk.dll`), `whisper-rs` (ggml) | `libvosk.so`, `whisper-rs` |
| `MouseBackend`, `KeyboardBackend` | `core-input` | `SendInput` (Win32) | `uinput` / XTest / `ydotool` |
| `TextInjector` | `core-input` | `KEYEVENTF_UNICODE` + Clipboard fallback | X11/Wayland virtual keyboard / clipboard |
| `ClipboardAccess` | `core-input` | Win32 Clipboard API (`CF_UNICODETEXT`) | `wl-clipboard` / X11 selection |
| `AppLauncher` | `core-input` | `ShellExecuteW` + `shell:AppsFolder\<AUMID>` | `xdg-open` / `std::process::Command` |
| `ForegroundProbe` | `core-input` | `GetForegroundWindow`, `TokenIntegrityLevel`, `OpenInputDesktop` | X11 EWMH / AT-SPI2 / compositor IPC |
| `ImeDetector` | `core-input` | `CreateToolhelp32Snapshot` quét tiến trình | Kiểm tra IBus / Fcitx |
| `FeedbackSink` | `ui-overlay` | `PlaySoundW` + WinRT `SpeechSynthesizer` / SAPI `ISpVoice` | `cpal`/ALSA + `speech-dispatcher` |
| `OverlayHandle` | `ui-overlay` | Win32 layered window + `PostMessageW` | Wayland layer-shell / X11 override-redirect |
| `Autostart` | `app` | Registry `HKCU\...\Run` | `~/.config/autostart/*.desktop` |
| `SingleInstance` | `app` | Named Mutex (`CreateMutexW`) | File lock (`flock`) / Unix domain socket |

---

## 7. State machine chế độ

```mermaid
stateDiagram-v2
    [*] --> Sleeping
    Sleeping --> Command: wake word ("máy tính ơi", "hey computer")
    Command --> Sleeping: "đi ngủ", "go to sleep", timeout không hoạt động (30s)
    Command --> Dictation: "bắt đầu gõ", "start dictation"
    Dictation --> Command: "dừng gõ", "stop dictation"
    Command --> Grid: "lưới chuột", "mouse grid"
    Grid --> Command: "nhấp", "click", "hủy", "cancel"
    Command --> Confirm: lệnh nguy hiểm (hoặc confirm_all_commands)
    Confirm --> Command: "đồng ý", "yes", "không", "no", timeout 5s
    Dictation --> Sleeping: "đi ngủ", "go to sleep"
    Grid --> Sleeping: "đi ngủ", "go to sleep"
    Sleeping --> Paused: tray hoặc hotkey người chăm sóc
    Command --> Paused: tray hoặc hotkey người chăm sóc
    Dictation --> Paused: tray hoặc hotkey người chăm sóc
    Grid --> Paused: tray hoặc hotkey người chăm sóc
    Confirm --> Paused: tray hoặc hotkey người chăm sóc
    Paused --> Sleeping: tray hoặc hotkey người chăm sóc
```

### Bảng chuyển trạng thái & phản hồi

| Từ trạng thái | Sự kiện / điều kiện | Sang trạng thái | Hành động | Phản hồi |
|---|---|---|---|---|
| `Sleeping` | Wake phrase khớp, `mean_conf >= wake_threshold` (0.75), độ dài đoạn `<= 2.5 s`, khoảng lặng trước `>= 300 ms` (tùy chọn) | `Command` | Chuyển grammar sang Command, reset bộ đếm idle | Beep *đã thức* + đổi status bar |
| `Command` | `"đi ngủ"` / `"go to sleep"` hoặc idle `>= command_idle_timeout_sec` (30 s, tắt được) | `Sleeping` | Chuyển grammar sang Sleeping; nhả mọi phím giữ an toàn | Beep *đi ngủ* + đổi status bar |
| `Command` | `"bắt đầu gõ"` / `"start dictation"` | `Dictation` | Lazy-load Whisper nếu chưa nạp, chuyển grammar Vosk sang lệnh thoát/chỉnh sửa | Beep *lệnh OK* + status bar báo đang gõ |
| `Command` | `"lưới chuột"` / `"mouse grid"` | `Grid` | Khởi tạo `GridModel`, hiện overlay lưới trên màn hình đích, grammar sang Grid | Beep *lệnh OK* |
| `Command` | Khớp lệnh `dangerous = true` (hoặc `confirm_all_commands = true`) | `Confirm` | Lưu `pending`, đặt `deadline = now + 5 s`, chuyển grammar sang Confirm | TTS hỏi xác nhận + status bar |
| `Confirm` | `"đồng ý"` / `"yes"` (khớp exact/alias, không fuzzy) | `Command` | Đưa `pending.action` vào Executor | Beep *lệnh OK* |
| `Confirm` | `"không"` / `"no"` / `"hủy"` / `"cancel"` / hết 5 s | `Command` | Bỏ `pending` | Beep *đi ngủ* / *hủy* |
| `Dictation` | `"dừng gõ"` / `"stop dictation"` / `"dừng lại"` / `"stop"` | `Command` | Chuyển grammar về Command, cập nhật đồng hồ idle Whisper | Beep *lệnh OK* |
| `Dictation` | `"đi ngủ"` / `"go to sleep"` | `Sleeping` | Về Sleeping | Beep *đi ngủ* |
| `Grid` | `"nhấp"` / `"nhấp đúp"` / `"nhấp phải"` / `"thả"` | `Command` (hoặc giữ `Grid` nếu bật "lưới bền") | Ẩn grid, `SendInput` click tại tâm ô | Beep *lệnh OK* |
| `Grid` | `"hủy"` / `"cancel"` / `"dừng lại"` / `"stop"` | `Command` | Ẩn grid | Beep *lệnh OK* |
| `Grid` | `"đi ngủ"` / `"go to sleep"` | `Sleeping` | Ẩn grid | Beep *đi ngủ* |
| Mọi chế độ (trừ `Paused`) | `"nhả phím"` / `"release keys"` | Giữ nguyên | Executor gọi `release_all_modifiers()` ngay | Beep *lệnh OK* |
| Mọi chế độ | Tray "Tạm dừng micro" hoặc `caretaker_pause_hotkey` | `Paused` | Ngừng feed âm thanh, ẩn grid, nhả phím | Beep *đi ngủ* + tray gạch chéo |
| `Paused` | Tray "Tiếp tục" hoặc `caretaker_pause_hotkey` | `Sleeping` | Mở lại pipeline nghe wake word | Beep *đã thức* |

### Grammar Vosk theo trạng thái

Mỗi trạng thái có bộ grammar JSON + `"[unk]"` riêng (chỉ tạo lại recognizer, không nạp lại model):

- **`Sleeping`:** Chỉ `wake_words` (+ lệnh khẩn cấp? Lưu ý để tránh kích hoạt nhầm trong `Sleeping`, cân nhắc chỉ giữ `wake_words` ở `Sleeping`; lệnh `"dừng lại"`/`"hủy"`/`"nhả phím"` luôn nằm trong **mọi trạng thái hoạt động** `Command`, `Dictation`, `Grid`, `Confirm`).
- **`Command`:** Toàn bộ lệnh có `"command"` trong `modes` + lệnh khẩn cấp toàn cục (`"dừng lại"`, `"stop"`, `"hủy"`, `"cancel"`, `"nhả phím"`, `"release keys"`).
- **`Dictation`:** Chỉ lệnh thoát (`"dừng gõ"`, `"stop dictation"`, `"đi ngủ"`, `"go to sleep"`), chuyển ngôn ngữ, `"xóa câu vừa rồi"`/`"scratch that"`, và lệnh khẩn cấp toàn cục.
- **`Grid`:** Số 1–9 (hoặc 1..`N*M` ở chế độ dense), lệnh tinh chỉnh nhanh (`"nhích trái"`, `"nhích phải"`, `"nhích lên"`, `"nhích xuống"`, `"nudge left/right/up/down"`), `"quay lại"`/`"back"`, `"nhấp"`/`"click"`, `"nhấp đúp"`, `"nhấp phải"`, `"kéo"`/`"mark"`, `"thả"`/`"drag here"`, `"màn hình {n}"`, `"đi ngủ"`, và lệnh khẩn cấp toàn cục.
- **`Confirm`:** `"đồng ý"`/`"yes"`, `"không"`/`"no"`, và lệnh khẩn cấp toàn cục.
- **`Paused`:** Không chạy recognizer.

---

## 8. Pipeline âm thanh (`core-audio`)

### 8.1. Thu âm, downmix & resample

- Thu bằng `cpal` (WASAPI shared mode). Hỗ trợ mọi sample rate / channel / format driver trả về (48 kHz stereo, 44.1 kHz, `f32`/`i16`).
- Callback realtime chỉ chuyển mẫu về `f32` rồi đẩy vào ring buffer `rtrb` (SPSC lock-free). Không alloc, không lock, không log. Đầy buffer → tăng `dropped_frames: AtomicU64`.
- Thread `dsp-vad` downmix về mono và resample bằng `rubato` xuống **16 kHz mono**, xuất khung **16 ms (`earshot::FRAME_SIZE = 256` mẫu `i16`)** khớp chính xác với `earshot v2.0.0` (đã xác minh ở Spike 3; khi dùng backend dự phòng `webrtc-vad` thì khung 10/20/30 ms).

### 8.2. VAD 2 tầng & ánh xạ độ nhạy

1. **Tầng 1 — Energy gate:** Tính RMS từng khung và cập nhật noise floor thích nghi theo trung bình động hàm mũ (EMA) khi không có tiếng nói. Loại bỏ im lặng với chi phí CPU gần 0.
2. **Tầng 2 — VAD ML/thống kê:**
   - Mặc định: **`earshot` v2.0.0** (pure-Rust ML VAD 40-mel + mạng nơ-ron nhẹ, đã xác minh ở Spike 3: `Detector::default_boxed()`, `predict(&[i16; 256]) -> Score`, `score.as_f32()` trả xác suất `0.0..=1.0`, `score.is_voice()` ngưỡng mặc định 0.5).
   - Phương án thay thế: `webrtc-vad`.
   - Tùy chọn feature `silero` (Silero VAD qua `ort` / ONNX Runtime) cho môi trường ồn — **tắt mặc định** vì tăng ~10–20 MB DLL.
3. **`audio.vad_sensitivity` (0..100):** Ánh xạ sang ngưỡng energy gate (dB trên noise floor) và ngưỡng xác suất `score.as_f32()` của `earshot v2.0.0` (0 = ngưỡng cao/ít báo giả; 100 = ngưỡng thấp/nhạy cho người nói yếu). Nút **"Hiệu chỉnh tự động"** trong Settings đo 3 s im lặng để đặt noise floor ban đầu.

### 8.3. Segmenter

- **Pre-roll:** `300 ms` (ring nhỏ trước khi `SpeechStart`, giữ trọn phụ âm đầu).
- **Hangover:** `500 ms` ở `Command` / `800 ms` ở `Dictation` (cấu hình được; tăng thêm cho người nói chậm, ngắt quãng).
- **Độ dài tối thiểu:** `250 ms` (với dictation/Whisper nâng lên `400 ms` để hạn chế hallucination).
- **Độ dài tối đa:** `15 s` (cắt cưỡng bức để giới hạn bộ nhớ và độ trễ).

### 8.4. AudioSupervisor (tự khôi phục lỗi micro)

```mermaid
stateDiagram-v2
    [*] --> Running
    Running --> Faulted: DeviceNotAvailable / silent 10s / access denied
    Faulted --> Backoff: đóng stream cũ, báo beep lỗi 1 lần
    Backoff --> Reopening: chờ backoff (250ms, 500ms, 1s, 2s, 4s)
    Reopening --> Running: mở lại thành công (ưu tiên device_id, fallback default)
    Reopening --> Backoff: thất bại (nhân đôi delay, tối đa 4s)
```

- **Đổi thiết bị mặc định:** Đăng ký COM `IMMNotificationClient` (`IMMDeviceEnumerator::RegisterEndpointNotificationCallback`) bằng `#[implement]` trong `windows` crate. Nếu phức tạp quá mức cần thiết, fallback polling mỗi `3 s` **chỉ khi đang lỗi**.
- **Stream "câm":** Một số driver trả toàn `0` thay vì báo lỗi → nếu `10 s` liên tục `RMS == 0.0` tuyệt đối, coi là `AudioFault::SilentStream` và khởi động lại stream.
- **Windows Privacy chặn micro:** Khi mở stream lỗi quyền hoặc trả access denied → báo `AudioFault::PrivacyBlocked`, TTS + overlay hiển thị `"Micro đang bị Windows chặn"`, nút mở `ms-settings:privacy-microphone`.
- **Sleep / resume máy & khóa phiên:** Nghe `WM_POWERBROADCAST` (`PBT_APMRESUMEAUTOMATIC`) để khởi động lại pipeline audio; nghe `WTSRegisterSessionNotification` để tạm dừng khi session bị khóa/ngắt.
- **Chống spam thông báo:** Chỉ phát beep lỗi **một lần** mỗi chu kỳ chuyển `Running -> Faulted`.

---

## 9. STT (`core-stt`)

### 9.1. Vosk (Lệnh, wake word, partial, lệnh thoát dictation)

- Hai model small: `vosk-model-small-vn-0.4` và `vosk-model-small-en-us-0.15`.
- Bật `set_words(true)` để lấy độ tin cậy từng từ (`result_words` với `conf`), tính `mean_conf`.
- Dùng **grammar động** (mảng cụm từ JSON kèm `"[unk]"`). Grammar chỉ hoạt động trên *small models* (lookahead graph).
  - *Phát hiện thực tế Phase 0 trên `vosk-model-small-vn-0.4`:* grammar lookahead thu hẹp chặt tập từ vựng về các từ trong grammar, nhưng khi gặp tiếng nói ngoài grammar có thể ghép lại các từ rời trong grammar với độ tin cậy thấp (`mean_conf ~0.59`) thay vì luôn trả `"[unk]"` như `en-us-0.15`. Do đó tầng arbitration + NLU **bắt buộc** khớp trọn cụm lệnh và kiểm tra ngưỡng `mean_conf` (`command_threshold` / `wake_threshold`) thay vì chỉ dựa vào `"[unk]"`.
- Khi đổi chế độ hoặc hot-reload config → tạo lại recognizer với grammar mới (rẻ), **không** load lại model.
- Chỉ chuyển frame cho recognizer khi VAD báo có tiếng nói (CPU khi im lặng < 1%). Ngôn ngữ bị tắt trong `recognition.command_languages` thì không chạy recognizer đó.

### 9.2. Thuật toán Arbitration song ngữ (`vi` / `en`)

Khi cả hai recognizer `vi` và `en` đều bật và cùng trả về `Final` cho một đoạn nói:

1. Chuẩn hóa văn bản (`normalize`) và loại bỏ token `"[unk]"`; nếu rỗng bỏ qua nhánh đó.
2. Chạy `core-nlu` matcher cho từng nhánh (đúng ngôn ngữ / alias).
3. **Ưu tiên khớp trọn câu:** Nhánh nào khớp được một lệnh hợp lệ thắng nhánh không khớp.
4. **Cả hai cùng khớp:** Chọn nhánh có `mean_conf` cao hơn; nếu hòa nhau (chênh `< 1e-4`), chọn nhánh trùng `general.ui_language`.
5. **Kiểm tra ngưỡng:** So sánh `mean_conf` với `min_confidence` của lệnh (nếu có) hoặc `command_threshold` (`0.60`) / `wake_threshold` (`0.75`).
6. **Không khớp hoặc dưới ngưỡng:** Trả `Unknown`, phát beep *không hiểu* nhẹ (nếu bật), không thực thi gì.

### 9.3. Whisper (Dictation Mode)

- Dùng `whisper-rs` (ggml quantized), chạy theo từng utterance đã qua segmenter.
- **Lazy-load** khi người dùng vào `Dictation` lần đầu; tự **unload** sau `whisper_idle_unload_minutes` (mặc định `10`) để trả RAM.
- **Tier model:** `small-q5_1` (~190 MB, mặc định), `base-q5_1` (máy yếu), `phowhisper-small` (tùy chọn, người dùng tự import nếu không có sẵn), `custom`.
- **Micro-benchmark lần đầu:** Giải mã 5 s âm thanh mẫu để đo RTF (real-time factor). Nếu `RTF(small) > 0.6` → đề xuất chuyển sang `base`.
- **Kiểm tra AVX2 runtime:** Build whisper.cpp với AVX2 (tắt `GGML_NATIVE`). Lúc chạy kiểm tra `is_x86_feature_detected!("avx2")`; nếu thiếu → vô hiệu hóa Dictation Whisper và thông báo rõ.
- **Ngôn ngữ:** Mặc định theo `dictation.language` (`vi` hoặc `en`), chuyển nhanh bằng giọng nói. Chế độ `auto` có nhưng không mặc định.
- **Chống hallucination (đặc biệt tiếng Việt):**
  - Chỉ đưa vào Whisper đoạn đã qua VAD và `>= 400 ms`.
  - Tham số giải mã (`whisper-rs v0.16.0` / `whisper.cpp 1.8.3`, đã xác minh ở Spike 2): `set_no_context(true)`, `set_single_segment(true)` (cho đoạn ngắn), `set_temperature(0.0)`, `set_suppress_blank(true)`, `set_suppress_nst(true)`, đọc `segment.no_speech_probability()` và `token.token_data().plog`.
  - Loại kết quả nếu `no_speech_prob > 0.6` hoặc `avg_logprob < -1.0`.
  - Lọc blacklist sau normalize từ `hallucinations.toml` (các mẫu như `"hãy subscribe cho kênh"`, `"cảm ơn các bạn đã theo dõi"`, `"ghiền mì gõ"`, `"thanks for watching"`, …).
  - Loại chuỗi lặp vô hạn (cùng n-gram lặp `> 3` lần).
  - Hỗ trợ `initial_prompt` chứa tên riêng/thuật ngữ người dùng.
  - Chuẩn hóa đầu ra về **Unicode NFC** trước khi trả về Router.

---

## 10. NLU (`core-nlu`)

`core-nlu` đặt `#![forbid(unsafe_code)]`, hoàn toàn thuần logic.

- **Normalize (`normalize.rs`):** lowercase, ép Unicode **NFC**, gộp khoảng trắng thừa, bỏ dấu câu nhưng **giữ nguyên dấu thanh tiếng Việt**.
- **Parse số (`numbers_vi.rs`, `numbers_en.rs`):**
  - Tiếng Việt: chữ số đơn và ghép (`"hai mươi mốt"`, `"ba mươi lăm"`, `"năm"` vs `"lăm"`, `"một trăm lẻ năm"` / `"một trăm linh năm"`, `"nghìn"`/`"ngàn"`).
  - Tiếng Anh: `"one"`..`"twenty"`, `"thirty two"`, `"one hundred and five"`, v.v.
- **Sinh grammar (`grammar.rs`):** Mở rộng slot `{n}` trong phrase theo miền `[min, max]` sang các dạng số đọc bằng chữ (vi/en), loại trùng, thêm `"[unk]"`.
- **Matcher (`matcher.rs`):**
  1. Khớp chính xác (`phrases`).
  2. Khớp `aliases` người dùng.
  3. Khớp mờ (`strsim::normalized_levenshtein >= recognition.fuzzy_threshold`, mặc định `0.85`).
  - **Quy tắc an toàn:** Lệnh có `dangerous = true` **không bao giờ** khớp bằng fuzzy (chỉ exact hoặc alias).
  - Hỗ trợ `min_confidence` riêng cho từng lệnh.
- **Validator:** Kiểm tra `id` trùng, phrase trùng giữa các lệnh cùng `mode`, slot chưa khai báo, combo phím không hợp lệ, và **kiểm tra từ ngoài từ vựng Vosk (OOV)** thông qua API C chính thức **`vosk_model_find_word(model, word)`** (đã xác minh ở Phase 0: cả 2 model small chỉ chứa `HCLr.fst`/`Gr.fst`, không có `graph/words.txt` dạng text).
- **Dictation post-processing (`dictation_post.rs`):** Chuyển lệnh dấu câu (`"chấm"`, `"phẩy"`, `"chấm hỏi"`, `"chấm than"`, `"hai chấm"`, `"xuống dòng"`, `"đoạn mới"`, `"period"`, `"comma"`, `"new line"`, …), tự viết hoa đầu câu (`auto_capitalize`), khoảng trắng thông minh quanh dấu câu, và đánh dấu `"xóa câu vừa rồi"`/`"scratch that"`.
- **Học cách tôi nói (Personal Alias Learning):** Settings gọi IPC `StartLearnPhrase` → người dùng nói cụm từ 3 lần → engine chạy Vosk **không grammar** (free-form) → đề xuất chuỗi phổ biến nhất (chỉ gồm từ có trong từ vựng) → người dùng xác nhận lưu vào `commands.toml`.

---

## 11. Thực thi đầu vào (`core-input`)

- **Chuột (`win/sendinput.rs`):** `SendInput` với `MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK`, tọa độ chuẩn hóa `0..=65535` trên toàn virtual screen (`SM_XVIRTUALSCREEN`, `SM_YVIRTUALSCREEN`, `SM_CXVIRTUALSCREEN`, `SM_CYVIRTUALSCREEN`), hỗ trợ chính xác màn hình phụ đặt bên trái (tọa độ âm). Hỗ trợ click L/R/M, double, giữ/thả, kéo thả, cuộn dọc/ngang.
- **Bàn phím (`win/keys.rs`):** Định nghĩa theo **VK code**, dùng `MapVirtualKeyExW` điền scancode (tùy chọn `KEYEVENTF_SCANCODE` cho game/RDP). **`ModifierGuard` RAII** đảm bảo nhả các phím modifier theo thứ tự ngược trong `Drop`, không bao giờ để kẹt phím ngay cả khi xảy ra lỗi giữa chuỗi. Lệnh khẩn cấp `"nhả phím"` nhả toàn bộ modifier.
- **Gõ Unicode (`win/unicode_text.rs`):**
  - Chuẩn hóa **NFC** mọi chuỗi trước khi gửi.
  - Gửi theo lô `<= 64` ký tự, nghỉ `5–10 ms` giữa các lô.
  - Mỗi UTF-16 code unit gửi cặp `KEYEVENTF_UNICODE` down + up (giữ đủ surrogate pair); `\n` → `VK_RETURN`, `\t` → `VK_TAB`.
- **Clipboard fallback (`win/clipboard.rs`):**
  - `OpenClipboard` retry `10 × 20 ms`.
  - Lưu `CF_UNICODETEXT` cũ (giới hạn đã ghi chú: định dạng phi văn bản phức tạp có thể không sao lưu đầy đủ).
  - Ghi text mới kèm format `ExcludeClipboardContentFromMonitorProcessing` để không làm bẩn Clipboard History (Win+V).
  - Gửi `Ctrl+V`, chờ `clipboard_restore_delay_ms` (mặc định `200 ms`), khôi phục nội dung cũ.
- **Chiến lược gõ & phát hiện bộ gõ (`win/ime_detect.rs`):**
  - Phát hiện tiến trình `UniKeyNT.exe`, `EVKey64.exe`, `EVKey32.exe`, `OpenKey.exe`, `OpenKey64.exe` → cảnh báo một lần.
  - `dictation.inject_strategy = "auto" | "unicode" | "clipboard"` + `[dictation.per_app]` (ví dụ `"WindowsTerminal.exe" = "clipboard"`). Khi `"auto"` và phát hiện bộ gõ đang chạy → ưu tiên clipboard fallback.
- **UIPI & Secure Desktop (`win/uipi.rs`):**
  - Trước mỗi thao tác input: kiểm tra `GetForegroundWindow` → `GetWindowThreadProcessId` → `OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION)` → `GetTokenInformation(TokenIntegrityLevel)`. Nếu cửa sổ đích có integrity cao hơn Vocalis (và Vocalis không có `uiAccess`) → **không gửi**, TTS báo `"Cửa sổ này đang chạy quyền quản trị, Vocalis không điều khiển được"`.
  - Kiểm tra `OpenInputDesktop` / tên desktop ≠ `"Default"` → tạm dừng input (UAC / Lock screen / Ctrl+Alt+Del), hiển thị thông báo trên status bar.
  - Kiểm tra foreground đổi giữa lúc gõ lô → dừng phần còn lại, báo `"Cửa sổ đã thay đổi"`.
  - Kiểm tra giá trị trả về của `SendInput`; `0` → đọc `GetLastError` và log cảnh báo.
- **Hoàn tác gõ (`scratch that`):** Gửi số phím Backspace bằng số **UTF-16 code unit** của cụm dictation cuối, **chỉ khi** cửa sổ foreground chưa thay đổi.
- **Mở ứng dụng an toàn (`win/launch.rs`):** `ShellExecuteW` chỉ chấp nhận `target` đã khai báo trong `commands.toml` (đường dẫn file, shortcut `.lnk`, `shell:AppsFolder\<AUMID>`). Không bao giờ ghép chuỗi lệnh shell từ văn bản nhận dạng (chống voice injection). Lưu ý giới hạn: nếu người dùng tự chạy Vocalis bằng quyền admin, tiến trình con mở ra cũng thừa kế quyền admin trừ khi hạ quyền qua Explorer/`IShellDispatch2::ShellExecute` hoặc scheduled task.

---

## 12. UI Win32 (`ui-overlay`)

### 12.1. UI thread, message-only window & an toàn FFI

- Một thread duy nhất sở hữu toàn bộ cửa sổ Win32, chạy vòng lặp `GetMessageW`.
- Giao tiếp từ thread khác qua `crossbeam_channel` + `PostMessageW(hwnd_msg, WM_APP_WAKE, 0, 0)`.
- **Bảng thông điệp `WM_APP + n`:**
  - `WM_APP + 1` (`WM_APP_WAKE`): đánh thức vòng lặp đọc channel `UiCmd`.
  - `WM_APP + 2` (`WM_APP_TRAY`): callback click/menu từ `Shell_NotifyIconW`.
  - `WM_APP + 3` (`WM_APP_TIMER_FADEOUT`): làm mờ lệnh cuối sau 3 s.
- **Bọc RAII (`raii.rs`):** `OwnedHwnd`, `ReleaseDcGuard`, `OwnedGdiObj` (`DeleteObject`), `ClipboardGuard` (`CloseClipboard`), `ComGuard` (`CoUninitialize`).
- **`WNDPROC`:** `extern "system"`, bọc toàn bộ thân bằng `std::panic::catch_unwind`, log lỗi và trả `DefWindowProcW`. Con trỏ state lưu qua `GWLP_USERDATA` và giải phóng tại `WM_NCDESTROY`.
- **DPI:** `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)` + manifest. Phản ứng với `WM_DISPLAYCHANGE` và `WM_DPICHANGED` để tính lại hình học.

### 12.2. Status Bar Overlay

- Cửa sổ dạng "pill" click-through, topmost, không chiếm focus (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE`).
- Góc màn hình cấu hình được (`top-right`, `top-left`, `bottom-right`, `bottom-left`), đổi bằng giọng nói.
- Hiển thị đồng thời **biểu tượng + chữ + màu** chế độ, ngôn ngữ (`VI`/`EN`), **partial text** Vosk và lệnh cuối (tự mờ sau `3 s`), cùng trạng thái lỗi micro.

### 12.3. Mouse Grid

- Ex-style tương tự Status Bar; phủ toàn bộ màn hình đích (mặc định màn hình chứa con trỏ/foreground; đổi bằng `"màn hình {n}"`).
- Không bao giờ cướp focus: `ShowWindow(SW_SHOWNOACTIVATE)` và xử lý `WM_MOUSEACTIVATE -> MA_NOACTIVATE`.
- Render MVP: `SetLayeredWindowAttributes` với **color key** (nền trong suốt) + alpha tổng; vẽ GDI **double-buffer** (memory DC) các đường lưới và nhãn số trên ô nền đặc tương phản cao (mặc định chữ vàng `#FFFF00` / nền đen `#000000` / viền trắng `#FFFFFF`). Hỗ trợ theo High Contrast hệ thống (`accessibility.follow_system_high_contrast`).
- **Logic thuần (`grid/model.rs`, có unit test):**
  - **Đệ quy 3×3** (mặc định): đánh số theo **kiểu bàn phím điện thoại** (1–2–3 hàng trên, 4–5–6 hàng giữa, 7–8–9 hàng dưới). Nói số → thu nhỏ vào ô đó, lặp tới khi cạnh ô `< min_cell_px`. Hỗ trợ tối đa 4 lệnh số kết hợp lệnh **tinh chỉnh nhanh** (`"nhích trái/phải/lên/xuống"`, `"nudge left/right/up/down"`, bước mặc định 8 px cấu hình được) để đạt sai số `<= 10 px` tại mọi điểm trên màn hình 1920×1080. Có stack `back`/`quay lại`, đánh dấu `drag_mark`/`drag_drop`.
  - **Lưới dày (`dense`):** `N × M` ô đánh nhãn `1..=N*M` để chọn 1 lần.
  - Hiển thị **điểm tâm** ô hiện tại và **di chuyển con trỏ chuột thật** tới tâm sau mỗi bước.
- Khi click: ẩn grid trước khi gửi `SendInput` (tránh nhiễu thị giác), sau đó hiện lại nếu đang bật chế độ "lưới bền".

### 12.4. System Tray

- `Shell_NotifyIconW` trên UI thread; đổi icon theo chế độ (`Sleeping`, `Command`, `Dictation`, `Grid`, `Paused`, lỗi micro).
- Tooltip mô tả trạng thái. Menu: Ngủ/Thức, Chế độ, Ngôn ngữ, Mở cài đặt, Tạm dừng micro, Thoát.
- Đăng ký `RegisterWindowMessageW("TaskbarCreated")` để tự khôi phục icon khi `explorer.exe` khởi động lại.

### 12.5. Phản hồi âm thanh (`feedback/beep.rs`, `feedback/tts.rs`)

- **Beep:** Sinh sóng sine ngắn (`40–120 ms`, có envelope tránh click âm thanh) thành buffer WAV trong RAM, phát qua `PlaySoundW(SND_MEMORY | SND_ASYNC)`. Các âm phân biệt: *đã thức*, *đi ngủ*, *lệnh OK*, *không hiểu*, *lỗi*.
- **TTS:** **WinRT `Windows.Media.SpeechSynthesis.SpeechSynthesizer`** (offline) phát qua `MediaPlayer`, fallback **SAPI `ISpVoice`**.
- **Lưu ý thực tế môi trường hiện tại:** Máy phát triển hiện chỉ có giọng tiếng Anh (`David`, `Zira`, `Mark`), **chưa có giọng tiếng Việt `"Microsoft An"`**. Trong trường hợp thiếu giọng `vi-VN`, Vocalis tự động fallback sang beep và hiển thị hướng dẫn cài gói ngôn ngữ `vi-VN` trong Settings.

---

## 13. Settings UI & IPC

### 13.1. `vocalis-settings.exe` (`ui-settings`)

- Chạy thành **tiến trình riêng** bằng `eframe`/`egui` renderer **`glow`** (OpenGL, nhẹ hơn `wgpu`), bật **AccessKit** cho Narrator/NVDA.
- Đóng cửa sổ là trả lại 100% RAM egui/OpenGL; lỗi/crash Settings không làm chết engine giọng nói.
- Font: nạp **Segoe UI** từ `C:\Windows\Fonts` (đủ dấu tiếng Việt); fallback nhúng `Noto Sans`.
- Giao diện trợ năng: theme **High Contrast mặc định** (+ Dark/Light), **phóng chữ 100–250%**, vùng bấm tối thiểu **44×44 px**.
- Các trang: **Chung**, **Âm thanh** (thanh mức âm lượng realtime 10 Hz + hiệu chỉnh VAD 3 s), **Ngôn ngữ & Model** (tải/nhập/benchmark), **Lệnh & Macro** (form trực quan, kiểm tra từ vựng, "Học cách tôi nói", import/export, khôi phục mặc định), **Trợ năng**, **Giới thiệu**.
- Mọi trang điều khiển được bằng giọng nói khi Settings đang foreground (`"trang tiếp"`, `"trang âm thanh"`, `"lưu"`, `"đóng"`) kết hợp Mouse Grid.
- **Lưu cài đặt:** Ghi nguyên tử file TOML → engine hot-reload tự động (không cần nút "Áp dụng" thứ hai).
- **Downloader (`downloader.rs`):** Chỉ nằm trong `ui-settings` (`ureq` + `sha2`, HTTP Range resume, chỉ chấp nhận URL trong `models.manifest.toml`). Phải đảm bảo `cargo tree -p vocalis` **không chứa bất kỳ crate HTTP nào**.

### 13.2. Single Instance

- Named Mutex (`CreateMutexW`) ở `app`. Khi chạy `vocalis.exe` lần 2 → gửi lệnh IPC `OpenSettings` tới instance đang chạy rồi thoát.

### 13.3. Giao thức IPC (Named Pipe JSON Lines)

- Đường dẫn: `\\.\pipe\vocalis-<user-sid>` (đặt DACL chỉ cho phép user SID hiện tại truy cập).
- Khung truyền: mỗi message là 1 dòng JSON kết thúc bằng `\n`.

| Message | Hướng | Ví dụ Request JSON | Ví dụ Response / Event JSON |
|---|---|---|---|
| `GetStatus` | Settings → Engine | `{"id":1,"cmd":"GetStatus"}` | `{"id":1,"ok":true,"data":{"mode":"Command","lang":"vi","mic":"ok","whisper_loaded":false}}` |
| `ListDevices` | Settings → Engine | `{"id":2,"cmd":"ListDevices"}` | `{"id":2,"ok":true,"data":[{"id":"...","name":"Microphone (USB)","default":true}]}` |
| `SetDevice` | Settings → Engine | `{"id":3,"cmd":"SetDevice","device_id":"..."}` | `{"id":3,"ok":true}` |
| `MicLevel` | Engine → Settings (10 Hz khi subscribe) | `{"id":4,"cmd":"SubscribeMicLevel","enabled":true}` | `{"event":"MicLevel","rms":0.14,"vad":true}` |
| `StartLearnPhrase` | Settings → Engine | `{"id":5,"cmd":"StartLearnPhrase","command_id":"mouse.click","reps":3}` | `{"id":5,"ok":true}` |
| `LearnResult` | Engine → Settings | *(server push)* | `{"event":"LearnResult","command_id":"mouse.click","samples":["nhắp","nhắp","nhấp"],"suggested":"nhắp","oov":[]}` |
| `TestCommand` | Settings → Engine | `{"id":6,"cmd":"TestCommand","phrase":"cuộn xuống hai"}` | `{"id":6,"ok":true,"data":{"matched":"scroll.down","slots":{"n":2},"oov":[]}}` |
| `ReloadConfig` | Settings → Engine | `{"id":7,"cmd":"ReloadConfig"}` | `{"id":7,"ok":true,"warnings":[]}` |
| `RunBenchmark` | Settings → Engine | `{"id":8,"cmd":"RunBenchmark","model":"small-q5_1"}` | `{"id":8,"ok":true,"data":{"rtf":0.42,"recommend":"small-q5_1"}}` |
| `OpenSettings` | Instance 2 → Engine | `{"id":9,"cmd":"OpenSettings"}` | `{"id":9,"ok":true}` |

---

## 14. Cấu hình & hot-reload

### 14.1. Đường dẫn chuẩn

- Cấu hình (`%APPDATA%\Vocalis\`): `settings.toml`, `commands.toml`, `hallucinations.toml`.
- Dữ liệu cục bộ (`%LOCALAPPDATA%\Vocalis\`): `logs\`, `models\vosk\`, `models\whisper\`.

### 14.2. Quy tắc merge, migration & độ bền

- **Merge lệnh:** `commands.toml` (người dùng) chồng lên `commands.default.toml` (built-in, nhúng bằng `include_str!`) theo trường `id`. Người dùng có thể ghi đè hoặc tắt lệnh built-in bằng `disabled = true`.
- **`schema_version`:** Kiểm tra khi nạp; hỗ trợ migration tuần tự khi tăng version.
- **Ghi nguyên tử:** Ghi ra file tạm cùng thư mục rồi rename.
- **Hot-reload:** Theo dõi bằng `notify` (debounce `300 ms`) → parse + validate → nếu hợp lệ thì áp dụng ngay; nếu lỗi cú pháp/validation thì **giữ cấu hình cũ**, log kèm dòng/cột lỗi, thông báo TTS + overlay.
- **File hỏng/mất:** Đổi tên file hỏng thành `*.broken-<timestamp>.toml`, tự tạo lại file mặc định.

### 14.3. Mẫu `settings.toml`

```toml
schema_version = 1

[general]
ui_language = "vi"                 # vi | en
wake_words = ["máy tính ơi", "hey computer"]
sleep_words = ["đi ngủ", "go to sleep"]
command_idle_timeout_sec = 30
start_with_windows = false
caretaker_pause_hotkey = "Ctrl+Alt+Shift+P"

[audio]
device_id = ""                      # rỗng = mặc định hệ thống
fallback_to_default = true
vad_sensitivity = 60                # 0..100
vad_backend = "earshot"             # earshot | webrtc | silero
hangover_ms_command = 500
hangover_ms_dictation = 800
preroll_ms = 300

[recognition]
command_languages = ["vi", "en"]
wake_threshold = 0.75
command_threshold = 0.60
fuzzy_threshold = 0.85
confirm_all_commands = false

[dictation]
language = "vi"                     # vi | en | auto
whisper_model = "small-q5_1"        # base-q5_1 | small-q5_1 | phowhisper-small | custom
whisper_threads = 0                 # 0 = tự động
whisper_idle_unload_minutes = 10
inject_strategy = "auto"            # auto | unicode | clipboard
clipboard_restore_delay_ms = 200
auto_capitalize = true
initial_prompt = ""

[dictation.per_app]
"WindowsTerminal.exe" = "clipboard"

[feedback]
beep = true
tts = true
tts_voice = ""                      # rỗng = theo ngôn ngữ
volume = 0.6

[overlay]
position = "top-right"
scale = 1.25
high_contrast = true
follow_system_high_contrast = true

[grid]
mode = "recursive3x3"               # recursive3x3 | dense
dense_cols = 10
dense_rows = 6
min_cell_px = 12
nudge_step_px = 8
label_scale = 1.5
line_color = "#FFFFFF"
label_fg = "#FFFF00"
label_bg = "#000000"
opacity = 0.85
```

### 14.4. Mẫu `commands.toml`

```toml
schema_version = 1

[[command]]
id = "mouse.click"
phrases.vi = ["nhấp chuột", "bấm"]
phrases.en = ["click"]
aliases = []                        # người dùng thêm, mọi ngôn ngữ
modes = ["command", "grid"]
action = { type = "click", button = "left", count = 1 }

[[command]]
id = "scroll.down"
phrases.vi = ["cuộn xuống {n}", "cuộn xuống"]
phrases.en = ["scroll down {n}", "scroll down"]
slots.n = { kind = "number", min = 1, max = 20, default = 3 }
action = { type = "scroll", direction = "down", amount = "{n}" }

[[command]]
id = "app.close_window"
phrases.vi = ["đóng cửa sổ"]
phrases.en = ["close window"]
dangerous = true
action = { type = "key", combo = "Alt+F4" }

[[command]]
id = "user.open_zalo"
phrases.vi = ["mở za lô"]
action = { type = "launch", target = "C:\\Users\\Public\\Desktop\\Zalo.lnk" }

[[command]]
id = "user.sign_email"
phrases.vi = ["chèn chữ ký"]
action = { type = "sequence", steps = [
  { type = "type", text = "Trân trọng,\nNguyễn Văn A" },
  { type = "delay", ms = 100 },
  { type = "key", combo = "Ctrl+S" },
]}
```

### 14.5. Bộ lệnh built-in tối thiểu (song ngữ)

| Nhóm | Tiếng Việt | English |
|---|---|---|
| Chế độ | máy tính ơi · đi ngủ · bắt đầu gõ · dừng gõ · tiếng Anh · tiếng Việt | hey computer · go to sleep · start dictation · stop dictation · English · Vietnamese |
| Khẩn cấp | dừng lại · hủy · nhả phím | stop · cancel · release keys |
| Chuột | nhấp chuột · nhấp đúp · nhấp phải · giữ chuột · thả chuột · cuộn lên/xuống {n} · cuộn trái/phải | click · double click · right click · mouse down · mouse up · scroll up/down {n} · scroll left/right |
| Lưới | lưới chuột · {1–9} · nhích trái/phải/lên/xuống · quay lại · kéo · thả · màn hình {n} | mouse grid · {1–9} · nudge left/right/up/down · back · mark · drag here · monitor {n} |
| Bàn phím | enter · xóa · xóa từ · tab · thoát (Esc) · sao chép · dán · cắt · hoàn tác · làm lại · chọn tất cả · lưu · lên/xuống/trái/phải {n} | enter · delete · delete word · tab · escape · copy · paste · cut · undo · redo · select all · save · up/down/left/right {n} |
| Cửa sổ | chuyển cửa sổ · thu nhỏ · phóng to · đóng cửa sổ* · màn hình chính · mở start | switch window · minimize · maximize · close window* · show desktop · open start |
| Dictation | chấm · phẩy · chấm hỏi · chấm than · hai chấm · xuống dòng · đoạn mới · xóa câu vừa rồi | period · comma · question mark · exclamation mark · colon · new line · new paragraph · scratch that |
| Ứng dụng | mở {tên app trong cấu hình} · mở cài đặt | open {app} · open settings |
| Khác | lặp lại {n} lần · đọc trạng thái | repeat {n} times · read status |

(* = `dangerous = true`. Kết quả kiểm tra từ vựng thực tế Phase 0 qua `vosk_model_find_word`: tiếng Việt đạt 131/134 từ, chỉ thiếu `vocalis`, `za`, `zalo` → đổi `"mở cài đặt Vocalis"` thành `"mở cài đặt"`, ví dụ Zalo dùng `"mở gia lô"`; tiếng Anh đạt 77/79 từ, thiếu `backspace`, `vocalis` → đổi `"backspace"` thành `"delete"` (hoặc `"back space"`) và `"open Vocalis settings"` thành `"open settings"`.)

---

## 15. Quản lý model

- Thư mục lưu trữ: `%LOCALAPPDATA%\Vocalis\models\{vosk,whisper}\` kèm `manifest` cục bộ lưu checksum đã xác minh.
- Định dạng `assets/models.manifest.toml`:

```toml
[[model]]
name = "vosk-model-small-vn-0.4"
kind = "vosk"
lang = "vi"
url = "https://alphacephei.com/vosk/models/vosk-model-small-vn-0.4.zip"
size_bytes = 0            # cập nhật ở Phase 0
sha256 = "TBD"            # tính ở lần tải đầu Phase 0 và ghim cứng
license = "Apache-2.0"

[[model]]
name = "vosk-model-small-en-us-0.15"
kind = "vosk"
lang = "en"
url = "https://alphacephei.com/vosk/models/vosk-model-small-en-us-0.15.zip"
size_bytes = 0
sha256 = "TBD"
license = "Apache-2.0"

[[model]]
name = "ggml-small-q5_1"
kind = "whisper"
lang = "multi"
url = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small-q5_1.bin"
size_bytes = 0
sha256 = "TBD"
license = "MIT"
```

- **3 đường cài đặt model Whisper:** (a) tải qua trình hướng dẫn trong Settings (thanh tiến trình, resume bằng HTTP Range, kiểm SHA-256, chỉ URL có trong manifest); (b) "Nhập model từ file" (USB/offline); (c) bản installer "Full Offline" đóng gói sẵn `ggml-small-q5_1`.
- **Trust-on-first-download:** SHA-256 của 2 model Vosk và các model Whisper sẽ được tính trong lần tải đầu ở Phase 0 từ nguồn chính thức (`alphacephei.com`, `huggingface.co/ggerganov/whisper.cpp`) rồi ghim cứng vào `models.manifest.toml` để kiểm chứng về sau.

---

## 16. Xử lý lỗi, log, privacy & độ bền

- **Lỗi:** `thiserror` trong thư viện, `anyhow` chỉ ở binary (`app`, `ui-settings`). Không dùng `unwrap()`/`expect()` ở đường chạy thật (chỉ dùng trong test hoặc bất biến hằng số đã chứng minh).
- **Log:** `tracing` + `tracing-appender` (rolling file hàng ngày tại `%LOCALAPPDATA%\Vocalis\logs`). **Không bao giờ** log nội dung âm thanh hoặc ghi file WAV trừ khi bật cờ rõ ràng `--record-debug` (hoặc `--record-fixture` để phục vụ thu mẫu test có chủ đích).
- **Crash handling & supervisor:** Profile release giữ `panic = "unwind"`. Panic hook ghi log + thông báo TTS `"Vocalis gặp lỗi, đang khởi động lại thành phần…"`; thread `watchdog` khởi động lại pipeline audio/STT thay vì làm tắt cả ứng dụng.
- **Tiết kiệm năng lượng:** Tùy chọn gọi `SetProcessInformation(ProcessPowerThrottling)` (EcoQoS) khi ở `Sleeping` kéo dài (bật mặc định, tự tắt ngay khi thức).

---

## 17. Build & phân phối

- **Toolchain:** Edition **2024**, `rust-toolchain.toml` ghim bản **`1.101.0`**, MSRV `1.95` (theo yêu cầu `earshot v2.0.0`, thỏa điều kiện `>= 1.85`), target `x86_64-pc-windows-msvc`.
- **Biến môi trường cục bộ:** Đặt `LIBCLANG_PATH`, `GGML_NATIVE = "OFF"`, `GGML_AVX2 = "ON"` trong `.cargo/config.toml` mục `[env]` (không cần chỉnh biến môi trường hệ thống Windows).
- **Liên kết Vosk:** `crates/core-stt/build.rs` và `app/build.rs` thêm `cargo:rustc-link-search=native=<repo>/third_party/vosk` và tự động copy 4 DLL runtime (`libvosk.dll`, `libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll`) sang `target/<profile>` (tìm thư mục cha của `build` để tương thích layout Cargo 1.101+). Đã xác minh ở Phase 0: `libvosk.lib` kèm sẵn trong `vosk-win64-0.3.45.zip` link trực tiếp thành công với MSVC linker (`vosk-sys v0.2.0`), không cần sinh lại `.lib` bằng `lib.exe`.
- **Build whisper.cpp:** Cấu hình `GGML_AVX2=ON`, `GGML_FMA=ON`, `GGML_F16C=ON`, **`GGML_NATIVE=OFF`** qua `.cargo/config.toml` (được `whisper-rs-sys v0.15.0/build.rs` chuyển tiếp cho CMake) kèm toolchain [scripts/whisper-msvc-opt.cmake](file:///C:/dev/vocalis/scripts/whisper-msvc-opt.cmake) trong `scripts/package.ps1` để khắc phục việc `cmake-rs 0.1.58` bỏ sót cờ `/O2` trên Visual Studio generator (tăng tốc Whisper ~6.4×). Runtime kiểm tra `is_x86_feature_detected!("avx2" && "fma" && "f16c")` trước khi nạp model.
- **Profile release:** `lto = "fat"`, `codegen-units = 1`, `opt-level = 3`, `strip = true`, `debug = "line-tables-only"`, `panic = "unwind"`.
- **Tiết kiệm điện & phục hồi lỗi:** `app/src/power.rs` tự bật Windows **EcoQoS** (`ProcessPowerThrottling`) sau 15 s liên tục ở trạng thái `Sleeping` và tắt ngay khi thức; `app/src/main.rs` gắn panic hook ghi log + `orchestrator.rs` bọc các worker (`Vosk STT`, `Whisper Dictation`, `Input Executor`) bằng watchdog `catch_unwind` tự khởi động lại thành phần kèm thông báo TTS.
- **Đóng gói:** Inno Setup 6 ([installer/vocalis.iss](file:///C:/dev/vocalis/installer/vocalis.iss) + [scripts/package.ps1](file:///C:/dev/vocalis/scripts/package.ps1)), cài per-machine (`%ProgramFiles%\Vocalis`) hoặc per-user. Kèm 2 binary release + 4 DLL Vosk + 2 model Vosk small (`VocalisSetup.exe` ~77.3 MB `< 120 MB`); tùy chọn `-FullOffline` kèm `ggml-small-q5_1` và `-UiAccess`. Uninstaller hỏi giữ/xóa config và model.
- **Biến thể `uiAccess`:** File manifest riêng [assets/app.uiaccess.manifest](file:///C:/dev/vocalis/assets/app.uiaccess.manifest) với `uiAccess="true"` (kích hoạt khi build với `VOCALIS_UIACCESS=1`). Hướng dẫn ký số bằng `signtool` ghi trong [docs/UIACCESS.md](file:///C:/dev/vocalis/docs/UIACCESS.md). Không tự ký chứng chỉ giả.

---

## 18. Chiến lược kiểm thử

- **Unit test:** Mọi logic thuần (`core-nlu`, `grid/model.rs`, `segmenter.rs`, state machine, config loader/validator) chạy không cần Win32 và không cần model.
- **Snapshot test (`insta`):** Kiểm chứng grammar Vosk sinh ra từ `commands.default.toml`.
- **Integration test (`#[ignore]`):** Kiểm thử đầu-cuối với model Vosk/Whisper và WAV fixture; hướng dẫn chạy bằng `cargo test -- --ignored`.
- **Cờ CLI chẩn đoán:**
  - `--listen-debug`: in sự kiện VAD và kết quả STT/confidence ra console.
  - `--selftest`: smoke test tự động không chặn terminal mãi mãi.
  - `--exit-after <sec>`: tự thoát sạch sau `<sec>` giây cho kiểm tra overlay/process.
- **Kiểm thử thủ công:** Theo checklist [MANUAL_TESTS.md](file:///C:/dev/vocalis/docs/MANUAL_TESTS.md).
- **Cổng kiểm tra cuối mỗi Phase (bắt buộc xanh):**
  - `cargo fmt --all -- --check`
  - `cargo check --workspace --all-targets`
  - `cargo clippy --workspace --all-targets -- -D warnings`
  - `cargo test --workspace`

---

## 19. Quyết định kiến trúc (ADR)

### Các ADR đã chốt (từ đặc tả dự án)

| Mã | Quyết định | Trạng thái | Lý do & phương án loại bỏ |
|---|---|---|---|
| **ADR-01** | STT hybrid: **Vosk** small (`vi`+`en`) cho lệnh/wake/partial + **Whisper** (`whisper-rs` quantized) cho dictation | Đã chốt | Vosk độ trễ thấp, grammar động giúp người nói ngọng, CPU thấp; Whisper tốt cho câu tự do tiếng Việt có dấu nhưng chỉ chạy khi VAD kết thúc đoạn. Chưa chọn `sherpa-onnx` nhưng vẫn bọc sau trait để thay thế về sau. |
| **ADR-02** | VAD 2 tầng: energy gate (RMS + EMA) + VAD pure-Rust (`earshot`, dự phòng `webrtc-vad`), feature `silero` tắt mặc định | Đã chốt | Cân bằng CPU rất thấp khi im lặng và độ chính xác khi có tiếng ồn; không kéo 10–20 MB ONNX DLL ở bản mặc định. |
| **ADR-03** | Overlay/Grid/Tray viết Win32 thuần (`windows` crate); Settings viết `eframe`/`egui` (`glow`, `AccessKit`) ở **process riêng** | Đã chốt | Overlay cực nhẹ (~vài MB), độ trễ thấp; Settings tách process trả RAM khi đóng, tránh xung đột EventLoop winit/Win32. Loại Tauri (WebView2 >100 MB RAM); Slint để dự phòng. |
| **ADR-04** | Cargo workspace, cô lập code Windows sau trait + `#[cfg(windows)]` | Đã chốt | Cho phép test logic thuần mọi OS và mở rộng Linux sau này. |
| **ADR-05** | Phản hồi bằng beep sine tổng hợp trong RAM (`PlaySoundW`) + TTS WinRT (`SpeechSynthesizer`), fallback SAPI `ISpVoice` → beep | Đã chốt | Không cần file WAV hay thư viện audio output, chạy offline có sẵn trên Windows. Tự fallback beep nếu thiếu giọng `vi-VN`. |
| **ADR-06** | Cấu hình TOML có comment + hot-reload nguyên tử (`notify`, debounce 300 ms) | Đã chốt | Thân thiện người chỉnh tay, an toàn khi sửa lỗi cú pháp. |
| **ADR-07** | Đóng gói sẵn 2 model Vosk small (~75 MB); Whisper tải tùy chọn / import USB / installer Full Offline | Đã chốt | Chế độ lệnh và mouse grid hoạt động ngay 100% offline không cần Internet. |
| **ADR-08** | Chạy mặc định `asInvoker`; biến thể `uiAccess="true"` có ký số tùy chọn; phát hiện UIPI rõ ràng | Đã chốt | An toàn và tuân thủ mô hình bảo mật Windows; không tự nâng quyền âm thầm hay cố vượt UAC. |

### Các ADR bổ sung (đã được người dùng duyệt ngày 2026-12-27)

| Mã | Quyết định | Trạng thái | Lý do |
|---|---|---|---|
| **ADR-09** | Không dùng async runtime (`tokio`); toàn bộ dùng OS thread + `crossbeam-channel` blocking | Đã chốt | Giảm phụ thuộc, giảm RAM/binary, dễ suy luận độ trễ và tránh busy-wait. |
| **ADR-10** | Nguồn WAV fixture tiếng Việt: dùng cờ thu âm thật `vocalis.exe --record-fixture <file>` (chỉ ghi khi gọi rõ cờ); fixture tiếng Anh sinh bằng TTS Windows | Đã chốt | Máy dev không có giọng `vi-VN`; cho phép tạo fixture tiếng Việt thật cho Spike 1/2 và test tích hợp mà không vi phạm nguyên tắc không tự lưu âm thanh. |
| **ADR-11** | Đặt `LIBCLANG_PATH` trong `.cargo/config.toml` mục `[env]` | Đã chốt | Tránh chỉnh biến môi trường hệ thống Windows của người dùng; build tái lập được trong repo. |
| **ADR-12** | Lệnh có `dangerous = true` (và xác nhận `"đồng ý"`/`"yes"`) **không bao giờ** khớp bằng fuzzy | Đã chốt | Giảm thiểu rủi ro kích hoạt nhầm thao tác phá hủy với người nói ngọng hoặc môi trường ồn. |
| **ADR-13** | Đánh số lưới đệ quy 3×3 theo **kiểu bàn phím điện thoại** (1–2–3 trên cùng, 4–5–6 giữa, 7–8–9 dưới), kèm lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (bước mặc định 8 px) sau 4 bước số | Đã chốt | Nhất quán với Windows Speech Recognition, đồng thời giải quyết sai số ngang `±11.85 px` trên 1920×1080 sau 4 lệnh số để đạt `<= 10 px`. |

---

## 20. Rủi ro & câu hỏi mở

1. **API các crate chưa xác minh thực tế:** Phiên bản mới nhất của `earshot`, `vosk`, `whisper-rs`, `windows` phải được kiểm tra qua docs.rs / source registry bằng spike ở Phase 0–1 (Zero Hallucination Policy).
2. **Từ vựng `vosk-model-small-vn-0.4`:** Một số từ trong bảng lệnh built-in (như `"nhấp"`, `"lưới"`, `"za lô"`) có thể không tồn tại trong từ vựng model; cần kiểm tra `words.txt`/thử nghiệm grammar ở Phase 0 và thay từ đồng nghĩa nếu thiếu.
3. **Thời gian build & cấu hình `whisper.cpp`:** Lần build đầu trên Windows (CMake + LLVM/clang + MSVC) có thể mất 5–15 phút và dễ gặp lỗi `LIBCLANG_PATH`/CMake generator.
4. **Liên kết `libvosk.dll` (MinGW) với MSVC:** File zip `vosk-win64` thường build bằng MinGW, có thể cần tạo `.lib` từ `.def` bằng `lib.exe` và copy đúng bộ DLL runtime (`libgcc_s_seh-1.dll`, `libstdc++-6.dll`, `libwinpthread-1.dll` — xác nhận trong zip).
5. **Sai số Mouse Grid 4 bước (Đã chốt giải pháp — ADR-13):** Trên màn hình `1920×1080`, lưới đệ quy 3×3 sau 4 lệnh số có chiều rộng ô `23.7 px` (`±11.85 px`). Đã chốt phương án (3): giữ tối đa 4 lệnh số và bổ sung lệnh tinh chỉnh nhanh `"nhích trái/phải/lên/xuống"` (`"nudge left/right/up/down"`, mặc định `8 px`) để đạt `<= 10 px` tại mọi điểm.
6. **Giới hạn Z-order ở bản thường (`asInvoker`):** Cửa sổ `WS_EX_TOPMOST` vẫn bị Start menu, taskbar hoặc game fullscreen exclusive che; chỉ bản `uiAccess` ký số mới khắc phục được phần Start menu/taskbar.
7. **Chênh lệch phần cứng máy phát triển:** Máy hiện tại là **Intel Core i3-10105 (4 lõi/8 luồng, 15.4 GB RAM)** thay vì máy chuẩn **i5-8xxx / 8 GB RAM** — các số đo hiệu năng (đặc biệt RSS) cần lưu ý chênh lệch này trong báo cáo benchmark.
