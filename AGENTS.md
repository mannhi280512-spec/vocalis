---
description: Quy tắc bắt buộc (Always On) cho mọi AI Agent (Google Antigravity) làm việc trên dự án Vocalis.
---

# AGENTS.md — Quy tắc phát triển & tự động hóa Vocalis

> **Chế độ:** `Always On` — Mọi phiên làm việc Antigravity trên repo này **bắt buộc** tuân thủ mà không cần người dùng nhắc lại.

## Tổng quan dự án
- **Tên:** Vocalis — Ứng dụng điều khiển máy tính bằng giọng nói 100% offline, song ngữ Việt–Anh (Windows).
- **Ngôn ngữ / Stack:** Rust (Edition 2024, toolchain `1.101.0`, target `x86_64-pc-windows-msvc`), Cargo workspace gồm 8 crate (`core-common`, `core-audio`, `core-stt`, `core-nlu`, `core-input`, `ui-overlay`, `ui-settings`, `app`).
- **Nguyên tắc kiến trúc bất di bất dịch:**
  - `vocalis.exe` (`app`) **100% offline**, tuyệt đối không thêm thư viện HTTP/TLS hoặc kết nối Internet vào tiến trình chính.
  - Mọi tác vụ mạng (tải model, kiểm tra cập nhật) **chỉ** nằm trong `vocalis-settings.exe` (`crates/ui-settings`).
- **Nguồn phiên bản duy nhất:** `[workspace.package].version` trong `Cargo.toml` (đồng bộ sang `VERSION`, `installer/vocalis.iss`, `CHANGELOG.md`, `update-manifest.json`).

## Bộ quy tắc chi tiết (bắt buộc đọc khi liên quan)
- `.agents/rules/development.md` — Quy trình code, kiểm thử, lint và build.
- `.agents/rules/github-sync.md` — Quy tắc đa lập trình viên, nhánh cá nhân, đồng bộ, PR và cấm lệnh phá hủy.
- `.agents/rules/versioning.md` — Conventional Commits, Semantic Versioning 2.0.0 và ghi chú `.changes/`.
- `.agents/rules/security.md` — Quét secret, bảo vệ dữ liệu người dùng và an toàn dependency.
- `.agents/rules/release.md` — Quy trình phát hành tập trung qua `main`, CHANGELOG.md và update-manifest.json.

## Chu trình 18 bước bắt buộc cho MỌI nhiệm vụ thay đổi mã nguồn

Mỗi khi người dùng yêu cầu thêm tính năng, sửa lỗi, tối ưu, chỉnh UI hoặc thay đổi mã nguồn:

1. Đọc quy tắc dự án (`AGENTS.md` và các rule trong `.agents/rules/`).
2. Kiểm tra `git status`, nhánh hiện tại, và tài khoản GitHub (`gh auth status` nếu có).
3. Đồng bộ mã nguồn an toàn (`git fetch`, cập nhật nhánh cá nhân `dev/<github-username>` và tích hợp `main`).
4. Phân tích phạm vi ảnh hưởng trước khi sửa.
5. Thực hiện đúng yêu cầu, không viết lại kiến trúc ngoài phạm vi.
6. Kiểm tra lại toàn bộ diff (`git diff`).
7. Chạy lint (`cargo clippy --workspace --all-targets`).
8. Chạy format / type check (`cargo fmt --check`, `cargo check --workspace`).
9. Chạy test liên quan (`cargo test --workspace --lib` hoặc crate tương ứng).
10. Chạy build phù hợp (`cargo build`).
11. Tự sửa mọi lỗi phát sinh do thay đổi của mình.
12. Kiểm tra bảo mật & không có secret / file dữ liệu lớn / file audio cá nhân trong staging.
13. Tạo file ghi chú cập nhật tiếng Việt duy nhất trong `.changes/` (dùng `scripts/changes-add.ps1`).
14. Tạo commit đúng chuẩn **Conventional Commits** (mô tả bằng tiếng Việt).
15. Tự động push lên **nhánh cá nhân** (`dev/<github-username>`), KHÔNG push trực tiếp lên `main`.
16. Tạo hoặc cập nhật **Pull Request** hướng vào `main` (nếu `gh` đã đăng nhập).
17. Xác minh remote đã nhận commit (`git ls-remote` / `git status`).
18. Báo cáo kết quả ngắn gọn, trung thực bằng tiếng Việt.

## Ngoại lệ & Điều cấm tuyệt đối
- Không commit sau từng lần lưu file; chỉ commit khi nhiệm vụ đã hoàn chỉnh và kiểm thử đạt.
- Không tạo commit rỗng; không commit khi người dùng chỉ hỏi hoặc yêu cầu phân tích.
- Nếu người dùng nói rõ "chưa push", "chỉ thử nghiệm" hoặc "chỉ phân tích", **phải tôn trọng**.
- **Cấm tự ý chạy:** `git push --force`, `git reset --hard`, `git clean -fd`, xóa nhánh của cộng tác viên, hoặc push trực tiếp vào nhánh của người khác.
- Không giả lập kết quả kiểm thử thành công; không push nếu kiểm thử bắt buộc thất bại.
- Không tăng phiên bản chính thức trên nhánh cá nhân; chỉ tăng qua quy trình Release trên `main`.
