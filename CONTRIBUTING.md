# Hướng dẫn đóng góp (CONTRIBUTING.md)

Cảm ơn bạn đã tham gia phát triển **Vocalis**!

## Quy trình cộng tác 2 lập trình viên
1. **Không** commit/push trực tiếp lên `main`.
2. Mỗi lập trình viên làm việc trên nhánh cá nhân: `dev/<github-username>`.
3. Trước mỗi nhiệm vụ, đồng bộ nhánh an toàn:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/sync.ps1
   ```
4. Tuân thủ quy ước **Conventional Commits** (tiêu đề ngắn gọn, mô tả tiếng Việt).
5. Với mỗi thay đổi ảnh hưởng sản phẩm, tạo ghi chú trong `.changes/`:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/changes-add.ps1 -Type feat -Bump minor -Scope settings -Title "mô tả ngắn" -Description "Chi tiết bằng tiếng Việt."
   ```
6. Kiểm tra trước khi push:
   ```powershell
   powershell -ExecutionPolicy Bypass -File scripts/verify.ps1 -Mode full
   ```
7. Push lên nhánh cá nhân và tạo **Pull Request** hướng vào `main`. Đợi CI xanh và ít nhất 1 review trước khi merge.

## Nguyên tắc kiến trúc
- Giữ `vocalis.exe` (`app`) **100% offline** (không thêm thư viện HTTP/TLS vào tiến trình chính).
- Mọi tính năng cần mạng (tải model, kiểm tra cập nhật) đặt trong `vocalis-settings.exe` (`crates/ui-settings`).
- Tuân thủ `AGENTS.md` và toàn bộ quy tắc trong `.agents/rules/`.
