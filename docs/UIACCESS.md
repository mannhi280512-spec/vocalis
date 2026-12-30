# Chế độ Manifest & Điều khiển cửa sổ hệ thống (UIPI / `requireAdministrator` / `uiAccess="true"`)

## 1. Bảng so sánh 3 chế độ manifest của `vocalis.exe`

| Khả năng điều khiển | Mặc định: `asInvoker` ([app.manifest](file:///C:/dev/vocalis/assets/app.manifest)) | `Run as Administrator` ([app.admin.manifest](file:///C:/dev/vocalis/assets/app.admin.manifest)) | `uiAccess="true"` ([app.uiaccess.manifest](file:///C:/dev/vocalis/assets/app.uiaccess.manifest)) |
|---|---|---|---|
| Ứng dụng thường (Chrome, Edge, Word, VS Code, Explorer) | ✅ Đầy đủ | ✅ Đầy đủ | ✅ Đầy đủ |
| **Windows Settings** (`SystemSettings.exe`, `Win+I`) | ✅ Đầy đủ | ✅ Đầy đủ | ✅ Đầy đủ |
| **Start Menu** (`Win`, phím mũi tên/Enter/click) | ✅ Phím/chuột OK *(overlay có thể bị Start che)* | ✅ Phím/chuột OK *(overlay có thể bị Start che)* | ✅ Đầy đủ **+ Overlay nằm trên Start/Taskbar** |
| **Task Manager, `regedit`, PowerShell Admin, Installer** (High Integrity) | ❌ Bị chặn bởi UIPI (Vocalis đọc TTS cảnh báo) | ✅ Điều khiển đầy đủ | ✅ Điều khiển đầy đủ |
| **UAC Secure Desktop / Màn hình khóa (`Win+L`) / `Ctrl+Alt+Del`** | ❌ Giới hạn bảo mật kernel của Windows | ❌ Giới hạn bảo mật kernel của Windows | ❌ Giới hạn bảo mật kernel của Windows |
| Yêu cầu chứng chỉ ký số & `%ProgramFiles%` | Không | Không *(hiện UAC 1 lần khi mở)* | **Bắt buộc** (Authenticode + `%ProgramFiles%`) |

> **Lưu ý:** `vocalis.exe` bản mặc định luôn nhúng [app.manifest](file:///C:/dev/vocalis/assets/app.manifest) (`level="asInvoker" uiAccess="false"`). Khi khởi chạy, engine ghi rõ quyền hiện tại vào log (`Standard (asInvoker)`, `Administrator`, hoặc `uiAccess`).

---

## 2. Cách build & chạy chế độ `Run as Administrator` (không cần chứng chỉ ký số)

Phù hợp khi bạn cần điều khiển ngay **Task Manager**, **Device Manager**, **PowerShell Admin** hoặc cửa sổ cài đặt phần mềm trên máy cá nhân mà chưa có chứng chỉ ký số Authenticode:

### Cách A — Chạy nhanh không cần build lại
Nhấp chuột phải vào `vocalis.exe` → chọn **Run as administrator**.

### Cách B — Build binary luôn yêu cầu quyền Admin (`VOCALIS_ADMIN=1`)
```powershell
$env:VOCALIS_ADMIN = "1"
cargo build --release -p vocalis
Remove-Item Env:VOCALIS_ADMIN
```
Hoặc đóng gói bộ cài bằng Inno Setup:
```powershell
.\scripts\package.ps1 -Admin
```
`app/build.rs` sẽ nhúng [app.admin.manifest](file:///C:/dev/vocalis/assets/app.admin.manifest) (`level="requireAdministrator"`).

> **Cảnh báo bảo mật:** Khi `vocalis.exe` chạy dưới quyền Administrator, các ứng dụng bạn mở trực tiếp qua hành động `launch` trong `commands.toml` sẽ kế thừa quyền Administrator. Chỉ dùng khi thực sự cần điều khiển cửa sổ hệ thống quyền cao.

---

## 3. Cách build chế độ chuẩn trợ năng `uiAccess="true"` (khuyến nghị khi phát hành)

Microsoft cung cấp cờ manifest **`uiAccess="true"`** dành riêng cho phần mềm Assistive Technology: vừa gửi được phím/chuột vào cửa sổ High Integrity **mà không nâng quyền tiến trình con**, vừa đưa Dynamic Island và Mouse Grid lên Z-band cao hơn Start Menu và Taskbar.

### Hai điều kiện bắt buộc của Windows
1. File `vocalis.exe` **phải được ký số (Authenticode Code Signing)** bằng chứng chỉ tin cậy (CA công cộng hoặc chứng chỉ nội bộ cài vào `Trusted Root Certification Authorities`).
2. File `vocalis.exe` **phải nằm trong thư mục tin cậy của hệ thống** (`C:\Program Files\Vocalis\` hoặc `C:\Program Files (x86)\Vocalis\`).

Nếu thiếu 1 trong 2 điều kiện, Windows sẽ từ chối khởi chạy với lỗi `ERROR_ELEVATION_REQUIRED` (`740`).

### Các bước build & ký số
```powershell
# 1. Build release kèm manifest uiAccess="true"
$env:VOCALIS_UIACCESS = "1"
cargo build --release -p vocalis
Remove-Item Env:VOCALIS_UIACCESS

# 2. Ký số bằng signtool.exe (Windows SDK)
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f <duong-dan-chung-chi.pfx> /p <mat-khau> target\release\vocalis.exe
signtool verify /pa /v target\release\vocalis.exe

# 3. Đóng gói và cài vào C:\Program Files\Vocalis
.\scripts\package.ps1 -UiAccess
```
