# Quy trình làm việc GitHub cho 2 lập trình viên (GITHUB_WORKFLOW.md)

## Mô hình nhánh
- `main`: nhánh ổn định, chỉ nhận thay đổi qua Pull Request.
- `dev/<github-username-1>`: nhánh cá nhân của lập trình viên 1.
- `dev/<github-username-2>`: nhánh cá nhân của lập trình viên 2.

## Chu trình hằng ngày
1. Đồng bộ an toàn:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/sync.ps1
   ```
2. Thực hiện thay đổi trên nhánh cá nhân `dev/<username>`.
3. Tạo ghi chú thay đổi trong `.changes/` bằng `scripts/changes-add.ps1`.
4. Kiểm tra cục bộ:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/verify.ps1 -Mode full
   ```
5. Commit theo chuẩn Conventional Commits, push lên nhánh cá nhân và tạo PR:
   ```powershell
   git push -u origin HEAD
   gh pr create --base main --fill
   ```
6. Đợi GitHub Actions CI (`ci.yml`) xanh và cộng tác viên review rồi merge vào `main`.

## Xử lý xung đột (Merge Conflict)
- Không dùng `git push --force`, `git reset --hard`, `git clean -fd`.
- Mở file bị conflict, phân tích cả hai phía và giữ lại đầy đủ chức năng hợp lệ.
- Chạy lại `scripts/verify.ps1 -Mode full` sau khi giải quyết conflict.

## Bảo vệ nhánh `main` (khuyến nghị)
Nếu gói GitHub hỗ trợ Branch Protection cho repository:
- Bật **Require a pull request before merging** (tối thiểu 1 approval).
- Bật **Require status checks to pass before merging** (`security-and-changes`, `rust-check`).
- Chặn **force pushes** và **deletions**.
- Nếu repository private dùng gói GitHub Free chưa hỗ trợ đủ rule, sử dụng `.githooks/pre-push` (đã có sẵn) để chặn push trực tiếp lên `main`.
