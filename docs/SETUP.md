# Hướng dẫn thiết lập môi trường (SETUP.md)

Dành cho lập trình viên thứ hai khi tham gia dự án **Vocalis** trên Windows.

## 1. Công cụ cần cài đặt
- **Git for Windows**
- **GitHub CLI (`gh`)**: `winget install --id GitHub.cli -e --source winget`
- **Rust toolchain**: `rustup` sẽ tự động đọc `rust-toolchain.toml` (channel `1.101.0`, target `x86_64-pc-windows-msvc`, `rustfmt`, `clippy`).
- **LLVM (`libclang`)** và Visual Studio Build Tools C++ (cần khi biên dịch `whisper.cpp` / `core-stt`).

## 2. Đăng nhập GitHub CLI
```powershell
gh auth login
# Chọn GitHub.com -> HTTPS -> Login with a web browser
gh auth status
```

## 3. Clone repository và kích hoạt Git Hooks
```powershell
git clone https://github.com/mannhi280512-spec/vocalis.git C:\dev\vocalis
cd C:\dev\vocalis
git config core.hooksPath .githooks
```

## 4. Tạo nhánh cá nhân
```powershell
$user = gh api user -q .login
git checkout -b "dev/$user"
git push -u origin "dev/$user"
```

## 5. Kiểm tra sức khỏe môi trường
```powershell
powershell -ExecutionPolicy Bypass -File scripts/doctor.ps1
```

## 6. Chạy kiểm thử & build
```powershell
cargo test -p core-common -p core-nlu -p ui-settings --lib
cargo build -p ui-settings
```

## 7. Sử dụng với Google Antigravity
Mở `C:\dev\vocalis` làm workspace trong Antigravity. File `AGENTS.md` và thư mục `.agents/rules/` sẽ tự động được nạp ở chế độ `Always On`.
