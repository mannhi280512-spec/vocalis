---
description: Quy tắc phát triển, kiểm thử, lint và build cho dự án Vocalis (Rust/Windows).
---

# Quy tắc phát triển (Development Rules)

- Giữ nguyên kiến trúc workspace 8 crate trong `Cargo.toml`.
- Không thêm thư viện HTTP/TLS (`reqwest`, `ureq`, v.v.) vào `app` (`vocalis.exe`) hoặc các crate lõi (`core-*`).
- Tuân thủ workspace lints: `unsafe_op_in_unsafe_fn = "deny"` và `clippy::all = "warn"`.
- Trước khi commit thay đổi mã nguồn Rust:
  - `cargo fmt --all -- --check`
  - `cargo clippy --workspace --all-targets`
  - `cargo test --workspace --lib`
  - Nếu có chỉnh UI hoặc binary chính: `cargo build --workspace`
- Không sửa các file dữ liệu lớn, model (`.bin`), file DLL third-party, hoặc file fixture cá nhân (`*.local.wav`).
- Khi thêm cấu hình mới cho `vocalis-settings`, đảm bảo mặc định an toàn offline và tương thích ngược với file `settings.toml` cũ (`#[serde(default)]`).
- Giữ giao diện tiếng Việt đúng chính tả, có dấu, hỗ trợ AccessKit và không chặn thao tác người dùng.
