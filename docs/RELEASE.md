# Quy trình phát hành phiên bản (RELEASE.md)

## Nguồn phiên bản duy nhất
- Nguồn chính thức: `[workspace.package].version` trong `Cargo.toml`.
- Tự động đồng bộ sang: `VERSION`, `installer/vocalis.iss`, `CHANGELOG.md`, `update-manifest.json`.

## Quy tắc Semantic Versioning 2.0.0
| Loại thay đổi | Mức tăng | Ví dụ |
| --- | --- | --- |
| `fix`, `perf`, sửa lỗi bảo mật tương thích ngược | `PATCH` | `0.1.0` → `0.1.1` |
| `feat`, thêm tính năng mới tương thích ngược | `MINOR` | `0.1.0` → `0.2.0` |
| `BREAKING CHANGE` hoặc `!` | `MAJOR` | `0.1.0` → `1.0.0` |
| `docs`, `style`, `test`, `ci`, `refactor` thuần | Không tăng | Giữ nguyên |

Khi có nhiều ghi chú cùng lúc, hệ thống tự chọn mức cao nhất (`MAJOR > MINOR > PATCH`).

## Xem trước & chạy thử (Dry-run)
```powershell
powershell -ExecutionPolicy Bypass -File scripts/version-preview.ps1
powershell -ExecutionPolicy Bypass -File scripts/release-prepare.ps1 -DryRun
powershell -ExecutionPolicy Bypass -File scripts/release-verify.ps1
```

## Phát hành qua GitHub Actions
Workflow `.github/workflows/release.yml`:
1. Chạy tự động khi code được merge vào `main` (có `concurrency: release-main` chống chạy trùng).
2. Kiểm tra tag `vX.Y.Z` chưa tồn tại.
3. Tổng hợp `.changes/` vào `CHANGELOG.md`, cập nhật `update-manifest.json` và đồng bộ version.
4. Tạo Release Pull Request (`release/vX.Y.Z`) nhắm vào `main` để bảo toàn quy tắc bảo vệ nhánh.
5. Sau khi Release PR được review & merge, tạo Git Tag `vX.Y.Z` và GitHub Release kèm release notes tiếng Việt.
