---
description: Quy trình phát hành tập trung (Release) từ main, CHANGELOG.md và update-manifest.json.
---

# Quy tắc phát hành (Release Rules)

- Chỉ phát hành chính thức từ nhánh `main` sau khi Pull Request đã được kiểm thử CI đạt và merge.
- Không cho phép hai tiến trình cùng phát hành một phiên bản (`concurrency` bắt buộc trong `.github/workflows/release.yml`).
- Trước khi tạo tag/release:
  1. Thu thập toàn bộ file chưa phát hành trong `.changes/`.
  2. Tính phiên bản mới bằng `scripts/version-preview.ps1` (SemVer 2.0.0).
  3. Cập nhật `[workspace.package].version` trong `Cargo.toml` và đồng bộ sang `VERSION`, `installer/vocalis.iss`, `CHANGELOG.md`, `update-manifest.json`.
  4. Kiểm tra tag `vX.Y.Z` chưa tồn tại để chống phát hành trùng.
  5. Chạy test/build xác minh (`scripts/release-verify.ps1`).
  6. Tạo Release PR (nếu `main` được bảo vệ) hoặc tag + GitHub Release sau khi PR merge.
- Nội dung `CHANGELOG.md` và `update-manifest.json` phải hoàn toàn bằng **tiếng Việt có dấu**, rõ nghĩa, không bịa tính năng/số liệu, không lộ thông tin nhạy cảm, ngày phát hành theo múi giờ Việt Nam (`UTC+7`).
- Sử dụng `scripts/rollback.ps1` (tạo revert PR/commit, không xóa lịch sử) khi cần khôi phục.
