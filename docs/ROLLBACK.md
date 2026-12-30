# Hướng dẫn khôi phục (ROLLBACK.md)

## 1. Rollback một commit hoặc bản phát hành an toàn (không xóa lịch sử)
```powershell
# Xem trước
powershell -ExecutionPolicy Bypass -File scripts/rollback.ps1 -Target <commit-hoặc-tag> -DryRun

# Thực hiện (tạo nhánh revert/rollback-xxxx)
powershell -ExecutionPolicy Bypass -File scripts/rollback.ps1 -Target <commit-hoặc-tag>
```
Sau đó kiểm tra lại bằng `scripts/verify.ps1 -Mode full`, push nhánh `revert/*` và mở Pull Request vào `main`.

## 2. Khôi phục từ bản sao lưu ngoại vi (`C:\dev-backups\`)
Trước khi triển khai tự động hóa, dự án đã được sao lưu thành:
- `git bundle` đầy đủ lịch sử Git (`vocalis-YYYYMMDD-HHMMSS.bundle`).
- File `.zip` mã nguồn (`vocalis-src-YYYYMMDD-HHMMSS.zip`).

Cách kiểm tra và khôi phục:
```powershell
git bundle verify C:\dev-backups\vocalis-<timestamp>.bundle
git clone C:\dev-backups\vocalis-<timestamp>.bundle C:\dev\vocalis-restored
```

## 3. Xử lý sự cố thường gặp
- **Workflow release bị dừng giữa chừng:** kiểm tra `git tag -l vX.Y.Z`; vì script chống phát hành trùng và hỗ trợ chạy lại an toàn, có thể kích hoạt lại `workflow_dispatch` sau khi sửa nguyên nhân.
- **Lỗi đăng nhập `gh`:** chạy lại `gh auth login` và xác minh bằng `gh auth status`.
