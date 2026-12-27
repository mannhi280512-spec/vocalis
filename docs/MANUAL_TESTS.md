# Danh mục kiểm thử thủ công Vocalis (`docs/MANUAL_TESTS.md`)

Tài liệu này gom các kiểm thử phụ thuộc phần cứng thật, môi trường Windows thực tế, giao diện overlay hoặc trải nghiệm người dùng mà test tự động không thay thế được. Ghi lại kết quả (`PASS` / `FAIL` / `BLOCKED`), ngày chạy và ghi chú sau mỗi đợt kiểm tra.

---

## Phase 1 — Core Audio, VAD & STT

### MT-P1-01 — Micro thật & phát hiện wake word
- **Mục đích:** Xác nhận thu âm WASAPI hoạt động và độ trễ nhận dạng wake word `< 400 ms`.
- **Tiền điều kiện:** Đã chạy `fetch-deps.ps1`, micro hoạt động bình thường, build được `vocalis.exe`.
- **Các bước:**
  1. Chạy `vocalis.exe --listen-debug`.
  2. Chờ 2 s yên tĩnh, nói `"máy tính ơi"`, nghỉ 2 s, nói `"hey computer"`.
  3. Quan sát timestamp từ `SpeechEnd` đến `Final`.
- **Kết quả mong đợi:** Cả hai wake phrase nhận đúng, `mean_conf >= 0.75`, độ trễ `< 400 ms`.
- **Kết quả / Ngày / Ghi chú:**

### MT-P1-02 — Im lặng 60 s ở chế độ Sleeping (CPU & RSS)
- **Mục đích:** Đo tải CPU và bộ nhớ khi không có tiếng nói.
- **Tiền điều kiện:** Phòng yên tĩnh, chưa vào Dictation.
- **Các bước:**
  1. Chạy `vocalis.exe --listen-debug`.
  2. Trong PowerShell khác chạy:
     ```powershell
     Get-Counter '\Process(vocalis)\% Processor Time' -SampleInterval 2 -MaxSamples 30
     Get-Process vocalis | Select-Object Name, WorkingSet64
     ```
- **Kết quả mong đợi:** CPU trung bình `< 1%`, `WorkingSet64 < 120 MB`.
- **Kết quả / Ngày / Ghi chú:**

### MT-P1-03 — Rút & cắm lại micro USB khi đang chạy
- **Mục đích:** Xác minh `AudioSupervisor` tự khôi phục trong `<= 5 s` mà không crash.
- **Tiền điều kiện:** Có micro USB hoặc tai nghe USB.
- **Các bước:**
  1. Chạy `vocalis.exe --listen-debug` và nói thử 1 lần.
  2. Rút micro USB, chờ 3 s.
  3. Cắm lại micro USB, đếm thời gian đến khi log báo stream hoạt động lại và nói thử.
- **Kết quả mong đợi:** Không crash, log cảnh báo rõ ràng, phát beep lỗi đúng 1 lần khi mất micro, tự nghe lại trong `<= 5 s` sau khi cắm.
- **Kết quả / Ngày / Ghi chú:**

### MT-P1-04 — Windows Privacy chặn quyền micro
- **Mục đích:** Xác minh cảnh báo thân thiện khi Windows chặn micro.
- **Tiền điều kiện:** Biết đường dẫn `Settings → Privacy → Microphone`.
- **Các bước:**
  1. Tắt quyền micro cho desktop apps trong Windows Settings.
  2. Chạy `vocalis.exe --listen-debug`.
  3. Bật lại quyền micro sau khi kiểm tra.
- **Kết quả mong đợi:** Thông báo rõ `"Micro đang bị Windows chặn"` (TTS/log/overlay), có hướng dẫn mở `ms-settings:privacy-microphone`, không crash hay lặp vô hạn thông báo.
- **Kết quả / Ngày / Ghi chú:**

---

## Phase 2 — Input, Router & Macro TOML

### MT-P2-01 — Gõ tiếng Việt đa ứng dụng (có & không có Unikey/EVKey)
- **Mục đích:** Xác nhận tiếng Việt có dấu (NFC) không bị vỡ hoặc mất dấu.
- **Tiền điều kiện:** Đã có model Whisper `small-q5_1` (hoặc `base-q5_1`).
- **Các bước:**
  1. Lần lượt mở: **Notepad**, **Word**, **Chrome**, **Edge**, **VS Code**, **Windows Terminal**.
  2. Thực hiện cả 2 lượt: (a) tắt Unikey/EVKey, (b) bật Unikey/EVKey chế độ tiếng Việt (Telex).
  3. Nói `"bắt đầu gõ"`, đọc `"Xin chào các bạn, hôm nay trời đẹp chấm"`.
- **Kết quả mong đợi:** Hiển thị đúng `Xin chào các bạn, hôm nay trời đẹp.` trên mọi ứng dụng. Khi Unikey/EVKey chạy, phát hiện được bộ gõ và cảnh báo một lần, tự chuyển clipboard fallback nếu `inject_strategy = "auto"`. Windows Terminal dùng đúng cấu hình `per_app`.
- **Kết quả / Ngày / Ghi chú:**

### MT-P2-02 — Hot-reload `commands.toml` & xử lý lỗi cú pháp
- **Mục đích:** Xác minh macro mới áp dụng `<= 1 s` và file lỗi giữ nguyên cấu hình cũ.
- **Tiền điều kiện:** Vocalis đang chạy.
- **Các bước:**
  1. Thêm lệnh mới `"mở máy tính"` (launch `calc.exe`) vào `%APPDATA%\Vocalis\commands.toml`, lưu file.
  2. Trong vòng 1 s nói `"mở máy tính"`.
  3. Cố tình sửa sai cú pháp TOML rồi lưu.
  4. Kiểm tra log/TTS và thử lại lệnh cũ `"mở máy tính"`.
- **Kết quả mong đợi:** Macro mới chạy ngay không cần restart. Khi lỗi cú pháp: báo lỗi kèm dòng/cột, lệnh cũ vẫn chạy bình thường.
- **Kết quả / Ngày / Ghi chú:**

### MT-P2-03 — Xác nhận lệnh nguy hiểm & timeout 5 s
- **Mục đích:** Không thực thi nhầm lệnh nguy hiểm khi không xác nhận.
- **Tiền điều kiện:** Đang mở cửa sổ thử nghiệm (vd Notepad có chữ).
- **Các bước:**
  1. Nói `"máy tính ơi"` → `"đóng cửa sổ"`.
  2. Giữ im lặng 6 s.
  3. Lặp lại `"đóng cửa sổ"`, nói `"không"`.
  4. Lặp lại `"đóng cửa sổ"`, nói `"đồng ý"`.
- **Kết quả mong đợi:** Lần 1 tự hủy sau 5 s; lần 2 hủy ngay; lần 3 mới gửi `Alt+F4`.
- **Kết quả / Ngày / Ghi chú:**

### MT-P2-04 — Kiểm tra không kẹt phím modifier
- **Mục đích:** Bảo đảm `Ctrl`/`Alt`/`Shift` luôn được nhả.
- **Tiền điều kiện:** Vocalis đang chạy.
- **Các bước:**
  1. Giữ modifier hoặc chạy macro nhiều tổ hợp phím rồi ngắt giữa chừng bằng `"dừng lại"` / `"nhả phím"`.
  2. Gõ thử chữ bình thường trên bàn phím hoặc mở On-Screen Keyboard kiểm tra trạng thái modifier.
- **Kết quả mong đợi:** Không có phím modifier nào bị giữ sáng.
- **Kết quả / Ngày / Ghi chú:**

---

## Phase 3 — Win32 Mouse Grid Overlay & Status Bar

### MT-P3-01 — Độ chính xác Mouse Grid trên 1920×1080
- **Mục đích:** Chạm tới 4 góc và tâm các nút nhỏ (nút Close, icon taskbar) bằng đệ quy 3×3.
- **Tiền điều kiện:** Màn hình 1920×1080.
- **Các bước:**
  1. Nói `"lưới chuột"`.
  2. Chọn 4 bước số để thu nhỏ về góc/nút mục tiêu (và dùng lệnh `"nhích trái/phải/lên/xuống"` nếu cần tinh chỉnh `<= 10 px`), quan sát con trỏ thật di chuyển tới tâm ô.
  3. Nói `"nhấp"`. Ghi nhận thời gian từ `Final` tới lúc grid hiển thị trong log.
- **Kết quả mong đợi:** Chạm chính xác mục tiêu với sai số `<= 10 px` (ADR-13); thời gian hiển thị grid `< 50 ms`.
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-02 — Đa màn hình, khác DPI (100% + 150%) & tọa độ âm
- **Mục đích:** Kiểm tra `PER_MONITOR_AWARE_V2` và chuẩn hóa `VIRTUALDESK`.
- **Tiền điều kiện:** 2 màn hình: 1 màn 100%, 1 màn 150%, bố trí 1 màn đặt bên trái màn chính (tọa độ X âm).
- **Các bước:**
  1. Nói `"lưới chuột"` trên màn chính, click thử 1 điểm.
  2. Nói `"màn hình hai"`, kiểm tra lưới phủ khít màn phụ (tọa độ âm / 150% DPI), click thử nút Start/biểu tượng trên màn phụ.
- **Kết quả mong đợi:** Lưới phủ đúng biên, nhãn rõ nét đúng tỷ lệ DPI, click trúng vị trí tâm ô.
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-03 — Không cướp focus bàn phím
- **Mục đích:** Bảo đảm người dùng đang gõ không bị mất con trỏ văn bản.
- **Tiền điều kiện:** Mở Notepad, con trỏ nhấp nháy trong vùng soạn thảo.
- **Các bước:**
  1. Gõ vài ký tự vào Notepad.
  2. Nói `"lưới chuột"` rồi nói `"hủy"`.
  3. Kiểm tra lại cửa sổ active và con trỏ gõ.
- **Kết quả mong đợi:** Focus vẫn nằm trong Notepad.
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-04 — Kéo thả file giữa hai cửa sổ Explorer
- **Mục đích:** Xác nhận luồng `"kéo"` + `"thả"`.
- **Tiền điều kiện:** Mở 2 cửa sổ File Explorer cạnh nhau, có 1 file thử.
- **Các bước:**
  1. Mở grid, di chuyển tới file thử, nói `"kéo"`.
  2. Di chuyển tới vùng trống của cửa sổ Explorer còn lại, nói `"thả"`.
- **Kết quả mong đợi:** File được di chuyển/sao chép sang cửa sổ đích.
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-05 — Không rò rỉ GDI object (200 lần mở/đóng grid)
- **Mục đích:** Kiểm tra RAII `OwnedGdiObj` / `ReleaseDcGuard`.
- **Tiền điều kiện:** Bật cột `GDI objects` trong Task Manager (tab Details) hoặc dùng script gọi `GetGuiResources`.
- **Các bước:**
  1. Ghi lại số GDI objects ban đầu của `vocalis.exe`.
  2. Mở và đóng Mouse Grid 200 lần (bằng lệnh hoặc `--selftest`).
  3. Ghi lại số GDI objects sau khi hoàn tất.
- **Kết quả mong đợi:** Số GDI objects không tăng dần (ổn định quanh mức ban đầu).
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-06 — Chế độ Windows High Contrast
- **Mục đích:** Xác nhận tuân thủ màu tương phản cao của hệ thống.
- **Tiền điều kiện:** `accessibility.follow_system_high_contrast = true`.
- **Các bước:**
  1. Bật Windows High Contrast (`Left Alt + Left Shift + Print Screen`).
  2. Mở Status Bar và Mouse Grid.
  3. Tắt High Contrast sau khi kiểm tra.
- **Kết quả mong đợi:** Màu overlay/grid tự chuyển sang bảng màu hệ thống, chữ và biểu tượng dễ đọc.
- **Kết quả / Ngày / Ghi chú:**

### MT-P3-07 — UIPI (cửa sổ quyền Admin) & UAC / Lock Screen
- **Mục đích:** Kiểm tra phản hồi an toàn khi không thể điều khiển cửa sổ bảo mật.
- **Tiền điều kiện:** Vocalis chạy quyền thường (`asInvoker`).
- **Các bước:**
  1. Mở Task Manager hoặc `regedit` (admin) làm cửa sổ foreground.
  2. Nói `"cuộn xuống"` hoặc `"lưới chuột"` + `"nhấp"`.
  3. Khóa màn hình (`Win + L`) rồi mở khóa lại, thử ra lệnh.
- **Kết quả mong đợi:** Với app admin: không gửi input âm thầm, TTS/overlay báo rõ `"Cửa sổ này đang chạy quyền quản trị, Vocalis không điều khiển được"`. Khi khóa màn hình: tạm dừng input an toàn và phục hồi sau khi mở khóa.
- **Kết quả / Ngày / Ghi chú:**

---

## Phase 4 — System Tray & Settings UI

### MT-P4-01 — Luồng hoàn chỉnh 100% bằng giọng nói
- **Mục đích:** Xác nhận người khuyết tật không cần chuột/bàn phím để cấu hình.
- **Tiền điều kiện:** Đã dựng xong `vocalis-settings.exe`.
- **Các bước:**
  1. Nói `"mở cài đặt Vocalis"`.
  2. Dùng lệnh giọng nói + Mouse Grid để: đổi micro → chỉnh độ nhạy VAD → thêm macro mới `"mở máy tính"` → lưu → đóng Settings.
  3. Nói `"mở máy tính"`.
- **Kết quả mong đợi:** Toàn bộ thao tác hoàn thành không chạm chuột/bàn phím; macro mới dùng được ngay.
- **Kết quả / Ngày / Ghi chú:**

### MT-P4-02 — Đóng/mở Settings & tác động RSS engine
- **Mục đích:** Kiểm tra lợi ích tách process.
- **Tiền điều kiện:** Vocalis đang chạy.
- **Các bước:**
  1. Ghi nhận RSS (`WorkingSet64`) của `vocalis.exe`.
  2. Mở `vocalis-settings.exe` (đo thời gian mở), sau đó đóng Settings.
  3. Ghi nhận lại RSS của `vocalis.exe` và xác nhận tiến trình `vocalis-settings.exe` đã thoát.
- **Kết quả mong đợi:** Mở Settings `< 1.5 s`, RSS của `vocalis.exe` không tăng giữ lại RAM egui/OpenGL.
- **Kết quả / Ngày / Ghi chú:**

### MT-P4-03 — Trình đọc màn hình Narrator & hiển thị tiếng Việt
- **Mục đích:** Kiểm tra AccessKit và font Segoe UI ở mọi cỡ chữ.
- **Tiền điều kiện:** Mở `vocalis-settings.exe`.
- **Các bước:**
  1. Bật Windows Narrator (`Win + Ctrl + Enter`), dùng Tab duyệt qua các control trên các trang.
  2. Chỉnh thang phóng chữ lần lượt `100%`, `150%`, `200%`, `250%`.
- **Kết quả mong đợi:** Narrator đọc đúng tên tiếng Việt/Anh của các control; dấu tiếng Việt rõ, không vỡ ô vuông ở mọi cỡ chữ.
- **Kết quả / Ngày / Ghi chú:**

### MT-P4-04 — Khởi động lại Explorer & chạy single instance
- **Mục đích:** Kiểm tra `TaskbarCreated` và named mutex.
- **Tiền điều kiện:** Vocalis đang chạy có icon trên system tray.
- **Các bước:**
  1. Trong PowerShell chạy:
     ```powershell
     Stop-Process -Name explorer -Force
     ```
     Chờ taskbar hiện lại, kiểm tra tray icon.
  2. Chạy `vocalis.exe` lần thứ 2.
- **Kết quả mong đợi:** Tray icon tự xuất hiện lại sau khi Explorer restart. Lần chạy thứ 2 chỉ mở cửa sổ Settings của instance đang chạy, không có 2 tiến trình `vocalis.exe`.
- **Kết quả / Ngày / Ghi chú:**

---

## Phase 5 — Đóng gói, Ổn định & Môi trường thực tế

### MT-P5-01 — Cài đặt 100% offline trên VM sạch (Windows 10 22H2 & Windows 11)
- **Mục đích:** Xác nhận bộ cài tự đủ phụ thuộc (`libvosk`, DLL runtime, model Vosk small).
- **Tiền điều kiện:** VM Windows 10 22H2 và Windows 11 sạch, ngắt mạng.
- **Các bước:**
  1. Chép installer sang VM và cài đặt.
  2. Khởi chạy Vocalis, thử wake word, lệnh điều khiển và Mouse Grid.
- **Kết quả mong đợi:** Cài và chạy ngay không cần Internet, không báo thiếu DLL.
- **Kết quả / Ngày / Ghi chú:**

### MT-P5-02 — Chạy liên tục 8 giờ
- **Mục đích:** Phát hiện rò rỉ bộ nhớ, handle, GDI hoặc treo pipeline.
- **Tiền điều kiện:** Bản build release.
- **Các bước:**
  1. Khởi chạy Vocalis và để chạy 8 giờ, xen kẽ các đợt nói lệnh, mở/đóng grid, dictation và im lặng.
  2. So sánh RSS, số Handle và GDI objects đầu/cuối phiên.
- **Kết quả mong đợi:** Không crash, RSS tăng `< 10%`, Handle/GDI ổn định.
- **Kết quả / Ngày / Ghi chú:**

### MT-P5-03 — Sleep/Resume máy & khóa phiên / Remote Desktop
- **Mục đích:** Kiểm tra phản ứng `WM_POWERBROADCAST` và `WTSRegisterSessionNotification`.
- **Tiền điều kiện:** Vocalis đang chạy.
- **Các bước:**
  1. Cho máy Sleep rồi đánh thức lại sau 15 s; thử nói wake word.
  2. Chuyển user/khóa phiên rồi quay lại (hoặc kết nối/ngắt RDP nếu có).
- **Kết quả mong đợi:** Pipeline audio tự khởi động lại sạch sẽ sau khi resume; không treo hay gửi nhầm input khi session bị khóa.
- **Kết quả / Ngày / Ghi chú:**
