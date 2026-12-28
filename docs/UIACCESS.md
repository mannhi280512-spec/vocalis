# Biến thể `uiAccess="true"` cho phần mềm Hỗ trợ Tiếp cận (Assistive Technology)

## 1. Tại sao cần `uiAccess="true"`?

Trên Windows 10/11, cơ chế **UIPI (User Interface Privilege Isolation)** ngăn ứng dụng chạy quyền thường (`asInvoker`, integrity Medium) gửi phím/chuột tới cửa sổ đang chạy quyền quản trị (High integrity: Task Manager, `regedit`, installer, cửa sổ PowerShell Admin) và đặt cửa sổ `WS_EX_TOPMOST` dưới Start Menu / Taskbar.

Microsoft cung cấp cơ chế chính thống dành riêng cho phần mềm trợ năng là cờ manifest **`uiAccess="true"`** (trong [app.uiaccess.manifest](file:///C:/dev/vocalis/assets/app.uiaccess.manifest)). Khi đáp ứng đủ 2 điều kiện bảo mật của Windows, `vocalis.exe` sẽ:
1. Gửi được phím/chuột tới ứng dụng chạy quyền Admin (vẫn chạy quyền User chuẩn, không biến ứng dụng con thành Admin).
2. Hiển thị Status Bar và Mouse Grid ở Z-band cao hơn (nằm trên Start Menu và Taskbar).

> **Lưu ý bảo mật:** Ngay cả với `uiAccess="true"`, Windows vẫn không cho phép bất kỳ phần mềm user-mode nào điều khiển **UAC Secure Desktop**, **màn hình khóa (`Win+L`)** hoặc màn hình **`Ctrl+Alt+Del`**. Vocalis phát hiện trạng thái này và tạm dừng gửi input an toàn (không bao giờ tìm cách vượt qua).

---

## 2. Hai điều kiện bắt buộc của Windows

Để Windows chấp nhận chạy một binary có `uiAccess="true"`, cả 2 điều kiện sau **bắt buộc** phải thỏa:
1. File `vocalis.exe` **phải được ký số (Authenticode Code Signing)** bằng chứng chỉ được tin cậy trong kho chứng chỉ của máy (Code Signing Certificate từ CA công cộng khi phân phối chính thức, hoặc chứng chỉ nội bộ do quản trị viên tổ chức cài vào `Trusted Root Certification Authorities`). **Không bao giờ tự ký bằng chứng chỉ giả cho bản phát hành.**
2. File `vocalis.exe` **phải được cài đặt trong thư mục tin cậy của hệ thống**, ví dụ:
   - `C:\Program Files\Vocalis\`
   - hoặc `C:\Program Files (x86)\Vocalis\`

Nếu thiếu 1 trong 2 điều kiện, Windows sẽ từ chối khởi chạy với lỗi `ERROR_ELEVATION_REQUIRED` (`740` — *"A referral was returned from the server"*).

---

## 3. Cách build biến thể `uiAccess` và ký số

### Bước 1: Build release kèm manifest `uiAccess="true"`
Trong PowerShell tại thư mục gốc dự án:
```powershell
$env:VOCALIS_UIACCESS = "1"
cargo build --release -p vocalis
Remove-Item Env:VOCALIS_UIACCESS
```
`app/build.rs` sẽ tự động nhúng [app.uiaccess.manifest](file:///C:/dev/vocalis/assets/app.uiaccess.manifest) thay cho [app.manifest](file:///C:/dev/vocalis/assets/app.manifest).

### Bước 2: Ký số bằng `signtool.exe` (Windows SDK)
Với chứng chỉ Code Signing hợp lệ (`.pfx` hoặc HSM/token):
```powershell
signtool sign /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 /f <duong-dan-chung-chi.pfx> /p <mat-khau> target\release\vocalis.exe
signtool verify /pa /v target\release\vocalis.exe
```

### Bước 3: Đóng gói và cài đặt vào `%ProgramFiles%\Vocalis`
Chạy `scripts\package.ps1 -UiAccess` rồi cài đặt ở chế độ **Install for all users** (`%ProgramFiles%\Vocalis`).

---

## 4. Phương án thay thế khi chưa có chứng chỉ ký số
- **Mặc định (khuyến nghị cho người dùng cá nhân):** Dùng bản `asInvoker` thông thường; tránh mở ứng dụng cần điều khiển dưới quyền Admin.
- **Tạm thời cho trường hợp đặc biệt:** Nhấp phải `vocalis.exe` → *Run as administrator* (lưu ý: mọi ứng dụng bạn mở từ lệnh `launch` sẽ kế thừa quyền Admin, cần cân nhắc an toàn trước khi dùng).
