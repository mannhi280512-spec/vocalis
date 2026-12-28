# Vocalis — Điều khiển máy tính bằng giọng nói 100% Offline (Việt–Anh)

**Vocalis** là phần mềm hỗ trợ tiếp cận (**Assistive Technology**) giúp điều khiển máy tính Windows 10/11 hoàn toàn bằng giọng nói, chạy **100% offline**, hỗ trợ song ngữ **Tiếng Việt & Tiếng Anh**, viết bằng **Rust**.

> **Sứ mệnh:** Dành cho người khuyết tật vận động tay (không dùng được hoặc hạn chế dùng chuột/bàn phím), người nói yếu/nói ngọng, và người thị lực kém. Mọi thao tác trong Vocalis — từ di chuột, kéo thả, đọc chính tả tiếng Việt có dấu đến mở Cài đặt và thêm macro — đều thực hiện được bằng giọng nói.

---

## Tính năng chính / Key Features

- **100% Offline & Riêng tư tuyệt đối:**
  - Chế độ lệnh, đánh thức (wake word) và Lưới chuột dùng **Vosk** (`vosk-model-small-vn-0.4` + `vosk-model-small-en-us-0.15`) với **grammar động** — chạy ngay sau khi cài, không cần Internet, không telemetry, không lưu âm thanh.
  - Tiến trình chính `vocalis.exe` **không chứa bất kỳ thư viện HTTP/mạng nào** (kiểm chứng qua `cargo tree -p vocalis`).
- **Đọc chính tả tiếng Việt có dấu (`whisper.cpp` / `whisper-rs`):**
  - Chuẩn hóa **Unicode NFC**, hỗ trợ lệnh dấu câu (*"chấm"*, *"phẩy"*, *"xuống dòng"*, *"xóa câu vừa rồi"*), tự lọc ảo giác (hallucination filter), tự giải phóng RAM khi rảnh (`lazy-load` & `idle-unload`).
  - Tự phát hiện bộ gõ tiếng Việt (**Unikey / EVKey / OpenKey**) và tự chuyển sang chiến lược **Clipboard an toàn** (khôi phục clipboard cũ, không làm bẩn Win+V Clipboard History).
- **Lưới chuột Win32 (`Mouse Grid`) & Thanh trạng thái (`Status Bar`):**
  - Vẽ Win32 GDI thuần click-through, không cướp focus bàn phím, hỗ trợ đa màn hình khác DPI (`PerMonitorV2`) và màn hình tọa độ âm.
  - Đệ quy 3×3 kiểu bàn phím điện thoại (1–9) kèm lệnh tinh chỉnh nhanh (*"nhích trái/phải/lên/xuống"*) đạt độ chính xác `<= 10 px` tại mọi điểm trên màn hình 1920×1080.
  - Phản hồi đa giác quan: màu + biểu tượng + chữ + âm thanh Beep tổng hợp trong RAM + Windows TTS offline; hỗ trợ tự theo **Windows High Contrast**.
- **An toàn cho người dùng:**
  - Lệnh nguy hiểm (`đóng cửa sổ` / `close window`) luôn hỏi xác nhận bằng giọng nói (*"đồng ý"* trong 5 giây) và **không bao giờ** khớp mờ (fuzzy).
  - Lệnh thoát khẩn cấp (*"dừng lại"* / *"stop"*, *"hủy"* / *"cancel"*, *"nhả phím"* / *"release keys"*) hoạt động ở mọi chế độ.
  - Phím tắt toàn cục cho người chăm sóc (`Ctrl+Alt+Shift+P`) để tạm dừng/bật lại micro tức thì.
- **Cửa sổ Cài đặt tách tiến trình (`vocalis-settings.exe`):**
  - Theme **High Contrast mặc định**, cỡ nút tối thiểu `44×44 px`, phóng đại `100%–250%`, hỗ trợ trình đọc màn hình **Narrator / NVDA (AccessKit)**, tính năng **"Học cách tôi nói"** (3 lần nói tự do để tạo alias cá nhân). Khi đóng Settings, toàn bộ RAM của giao diện được trả lại cho hệ thống.

---

## Cài đặt / Installation

### Cách 1: Dùng bộ cài `VocalisSetup.exe` (Khuyến nghị)
1. Chạy `VocalisSetup.exe` (bộ cài đã đóng gói sẵn DLL Vosk và 2 model Vosk Việt–Anh, chạy ngay không cần mạng).
2. Mở **Vocalis** từ Start Menu hoặc Desktop.
3. Nói **"máy tính ơi"** (hoặc **"hey computer"**) để đánh thức.
4. *(Tùy chọn cho Đọc chính tả)* Nói **"mở cài đặt"** → **"trang mô hình"** để tải model Whisper (`ggml-small-q5_1` hoặc `ggml-base-q5_1`), hoặc dùng nút **"Nhập model từ file"** từ USB.

### Cách 2: Build từ mã nguồn (Nhà phát triển)
Yêu cầu: Windows 10/11 x64, Rust `1.101.0` (`rust-toolchain.toml`), MSVC Build Tools 2022, CMake, LLVM (`libclang.dll` tại `C:\Program Files\LLVM\bin`), Inno Setup 6 (nếu đóng gói).
```powershell
# 1. Tải libvosk + 2 model Vosk small (+ Whisper nếu muốn)
.\scripts\fetch-deps.ps1

# 2. Build & chạy kiểm tra
cargo test --workspace
cargo build --release --workspace --bins

# 3. Đóng gói VocalisSetup.exe
.\scripts\package.ps1
```

---

## Danh sách lệnh built-in chính / Built-in Voice Commands

| Nhóm | Tiếng Việt | English |
|---|---|---|
| **Chế độ** | `máy tính ơi` · `đi ngủ` · `bắt đầu gõ` · `dừng gõ` · `tiếng Anh` · `tiếng Việt` | `hey computer` · `go to sleep` · `start dictation` · `stop dictation` · `English` · `Vietnamese` |
| **Khẩn cấp** | `dừng lại` · `hủy` · `nhả phím` | `stop` · `cancel` · `release keys` |
| **Chuột** | `nhấp chuột` · `nhấp đúp` · `nhấp phải` · `giữ chuột` · `thả chuột` · `cuộn lên/xuống {n}` | `click` · `double click` · `right click` · `mouse down` · `mouse up` · `scroll up/down {n}` |
| **Lưới chuột** | `lưới chuột` · `{1–9}` · `nhích trái/phải/lên/xuống` · `quay lại` · `kéo` · `thả` · `màn hình {n}` | `mouse grid` · `{1–9}` · `nudge left/right/up/down` · `back` · `mark` · `drag here` · `monitor {n}` |
| **Bàn phím** | `enter` · `xóa` · `xóa từ` · `tab` · `thoát` · `sao chép` · `dán` · `cắt` · `hoàn tác` · `lưu` | `enter` · `delete` · `delete word` · `tab` · `escape` · `copy` · `paste` · `cut` · `undo` · `save` |
| **Cửa sổ** | `chuyển cửa sổ` · `thu nhỏ` · `phóng to` · `đóng cửa sổ`* · `màn hình chính` · `mở start` | `switch window` · `minimize` · `maximize` · `close window`* · `show desktop` · `open start` |
| **Đọc chính tả** | `chấm` · `phẩy` · `chấm hỏi` · `chấm than` · `hai chấm` · `xuống dòng` · `xóa câu vừa rồi` | `period` · `comma` · `question mark` · `exclamation mark` · `colon` · `new line` · `scratch that` |
| **Cài đặt & Khác** | `mở cài đặt` · `trang tiếp` · `trang âm thanh` · `lưu cài đặt` · `đóng cài đặt` · `lặp lại {n} lần` · `đọc trạng thái` | `open settings` · `next page` · `audio page` · `save settings` · `close settings` · `repeat {n} times` · `read status` |

(\* = lệnh nguy hiểm, yêu cầu xác nhận `"đồng ý"` / `"yes"` trong 5 giây)

---

## Thêm Macro tùy chỉnh / Custom Macros

- **Cách dễ nhất:** Mở **Cài đặt Vocalis** → trang **Lệnh & Macro** → bấm **+ Thêm macro mới** (không cần viết TOML) → **Lưu & Áp dụng** (có hiệu lực trong `<= 1 s` không cần khởi động lại).
- **Chỉnh tay file TOML:** Sửa `%APPDATA%\Vocalis\commands.toml` — ví dụ:
```toml
schema_version = 1

[[command]]
id = "user.open_calc"
phrases.vi = ["mở máy tính"]
phrases.en = ["open calculator"]
modes = ["command"]
action = { type = "launch", target = "calc.exe" }
```

---

## Xử lý sự cố thường gặp / Troubleshooting

1. **Micro bị Windows Privacy chặn:**
   - Vocalis sẽ thông báo `"Micro đang bị Windows chặn"`. Vào *Windows Settings → Privacy & security → Microphone* (hoặc bấm nút **"Mở quyền Micro Windows"** trong trang *Âm thanh & VAD*) và bật quyền cho *Desktop apps*.
2. **Gõ tiếng Việt bị vỡ dấu khi bật Unikey / EVKey:**
   - Vocalis tự phát hiện `UniKeyNT.exe` / `EVKey64.exe` / `OpenKey.exe` và chuyển sang Clipboard fallback. Để ổn định nhất, khuyến nghị chuyển Unikey sang chế độ **E (Tiếng Anh)** khi đọc chính tả bằng Vocalis.
   - Với ứng dụng đặc thù (như `WindowsTerminal.exe`), thêm vào `[dictation.per_app]` trong `%APPDATA%\Vocalis\settings.toml`.
3. **Không điều khiển được Task Manager / ứng dụng chạy quyền Admin (UIPI):**
   - Đây là cơ chế bảo mật của Windows. Xem 3 giải pháp chi tiết (bao gồm biến thể ký số `uiAccess="true"`) tại [docs/UIACCESS.md](file:///C:/dev/vocalis/docs/UIACCESS.md).
4. **Không nghe giọng đọc tiếng Việt TTS:**
   - Windows cần gói giọng nói **Vietnamese (Microsoft An)** (*Settings → Time & language → Speech → Add voices*). Nếu máy chưa cài, Vocalis vẫn hoạt động bình thường và tự fallback sang âm Beep đa giác quan.
5. **CPU không hỗ trợ AVX2:**
   - Chế độ Lệnh (Vosk) và Lưới chuột vẫn chạy bình thường; chỉ Đọc chính tả (Whisper) sẽ tự tắt an toàn và thông báo rõ.

---

## Giấy phép / License

Phát hành theo giấy phép kép **MIT OR Apache-2.0**. Xem chi tiết tại [LICENSE](file:///C:/dev/vocalis/LICENSE) và [THIRD_PARTY_LICENSES.md](file:///C:/dev/vocalis/THIRD_PARTY_LICENSES.md).
