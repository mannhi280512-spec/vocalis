# Thư mục ghi chú thay đổi (`.changes/`)

Mỗi nhiệm vụ thay đổi mã nguồn tạo **một file Markdown riêng biệt** với mã định danh duy nhất:

```
.changes/YYYYMMDD-<github-username>-<slug>-<uniqueid>.md
```

Tạo nhanh bằng lệnh:

```powershell
powershell -ExecutionPolicy Bypass -File scripts/changes-add.ps1 -Type feat -Bump minor -Scope settings -Title "thêm thông báo cập nhật" -Description "Hiển thị thông báo phiên bản mới trong cửa sổ Cài đặt."
```

Khi phát hành phiên bản mới (`scripts/release-prepare.ps1`), hệ thống sẽ tự động tổng hợp các file `.md` (trừ `README.md`) vào `CHANGELOG.md`, cập nhật `update-manifest.json`, tăng phiên bản trong `Cargo.toml` / `VERSION` / `installer/vocalis.iss`, và chuyển các file đã phát hành vào `.changes/archive/` (hoặc xóa khỏi hàng đợi phát hành).
