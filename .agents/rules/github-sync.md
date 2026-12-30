---
description: Quy tắc cộng tác đa lập trình viên, đồng bộ nhánh GitHub và bảo vệ nhánh main.
---

# Quy tắc Git & Đồng bộ nhóm (GitHub Sync Rules)

## Mô hình nhánh
- `main`: nhánh ổn định, **chỉ nhận code qua Pull Request** sau bootstrap.
- `dev/<github-username-1>`: nhánh cá nhân của lập trình viên 1.
- `dev/<github-username-2>`: nhánh cá nhân của lập trình viên 2.

## Trước mỗi nhiệm vụ
1. Chạy `git status` để bảo toàn thay đổi chưa commit của người dùng.
2. Xác định tài khoản GitHub hiện tại (`gh api user -q .login` hoặc git config).
3. Đảm bảo đang ở đúng nhánh `dev/<github-username>` của người dùng đó.
4. Chạy `git fetch origin` và đồng bộ an toàn với `origin/main` (có thể dùng `scripts/sync.ps1`).
5. Nếu có xung đột (merge conflict):
   - Phân tích cả hai phía, giữ lại chức năng hợp lệ của cả hai.
   - Không chọn mù quáng `ours` hoặc `theirs`.
   - Hỏi người dùng nếu có xung đột nghiệp vụ.

## Sau mỗi nhiệm vụ hoàn chỉnh
- Commit đúng chuẩn Conventional Commits.
- Tự động push lên **nhánh cá nhân** (một đầu mối duy nhất, không dùng `post-commit` hook để push).
- Tạo hoặc cập nhật Pull Request (mặc định nhắm vào `main`).
- Không tự ý merge PR khi chưa được review.

## Cấm tuyệt đối
- `git push --force` / `--force-with-lease` lên `main` hoặc nhánh cộng tác viên.
- `git reset --hard` khi có thay đổi chưa commit.
- `git clean -fd`.
- Push trực tiếp lên `main` sau giai đoạn bootstrap.
- Push vào nhánh của lập trình viên khác.
- Xóa nhánh của lập trình viên khác.
