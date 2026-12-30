---
description: Quy chuẩn Conventional Commits, Semantic Versioning 2.0.0 và ghi chú .changes/.
---

# Quy tắc Commit & Phiên bản (Versioning Rules)

## Conventional Commits
Mỗi commit phải có tiền tố chuẩn, tiêu đề ngắn gọn, mô tả tiếng Việt:
- `feat:` thêm tính năng mới → đề xuất tăng **MINOR**
- `fix:` sửa lỗi → đề xuất tăng **PATCH**
- `perf:` cải thiện hiệu năng → đề xuất tăng **PATCH**
- `refactor:`, `style:`, `docs:`, `test:`, `build:`, `ci:`, `chore:`, `revert:` → **không** tự tăng phiên bản nếu không đổi hành vi người dùng.
- Commit có `!` hoặc `BREAKING CHANGE:` → tăng **MAJOR**.

Ví dụ:
- `feat(settings): thêm hộp thoại kiểm tra cập nhật phiên bản`
- `fix(input): sửa lỗi nhận dạng phím tắt khi IME đang bật`
- `perf(stt): giảm độ trễ giải mã Whisper trên CPU`
- `feat(ipc)!: thay đổi cấu trúc phản hồi Named Pipe`

Cấm commit message vô nghĩa: `update`, `fix`, `done`, `abc`, `new code`, `final final`.

## Semantic Versioning 2.0.0 (`MAJOR.MINOR.PATCH`)
- Nếu một đợt phát hành có nhiều thay đổi, chọn mức tăng cao nhất: `MAJOR > MINOR > PATCH`.
- **Không** tự tăng phiên bản chính thức trên nhánh cá nhân `dev/*`.
- Phiên bản nguồn duy nhất nằm tại `[workspace.package].version` trong `Cargo.toml`.

## Ghi chú thay đổi `.changes/`
- Mỗi nhiệm vụ thay đổi mã nguồn tạo **1 file duy nhất** trong `.changes/`:
  `.changes/YYYYMMDD-<username>-<slug>-<uniqueid>.md`
- Sử dụng `powershell -ExecutionPolicy Bypass -File scripts/changes-add.ps1` để tạo file đúng định dạng.
- Không sửa hoặc ghi đè file `.changes/` của lập trình viên khác.
