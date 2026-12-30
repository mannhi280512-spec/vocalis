---
description: Quy tắc bảo mật, cấm rò rỉ secret và bảo vệ dữ liệu người dùng Vocalis.
---

# Quy tắc bảo mật (Security Rules)

## Tuyệt đối KHÔNG commit / push lên GitHub
- `.env` và mọi file chứa biến môi trường nhạy cảm.
- API keys, Access Tokens (`ghp_*`, `github_pat_*`, `sk-*`, `AKIA*`, `AIza*`), private keys (`*.pem`, `*.key`, `*.pfx`, `*.p12`).
- Service account credentials, session, cookie.
- Dữ liệu cá nhân, file ghi âm người dùng (`*.local.wav`), model nặng (`models/`, `*.bin`).
- Build artifacts (`/target`, `/dist`, `*.exe`), third-party binaries (`/third_party/`), backup (`/backups/`, `*.bak`), logs chứa dữ liệu nhạy cảm.

## Nếu phát hiện secret trong lịch sử Git
1. Dừng ngay việc push dữ liệu liên quan.
2. Báo cáo **vị trí file và dòng**, tuyệt đối không in giá trị bí mật.
3. Khuyến nghị thu hồi và thay thế khóa (rotate key).
4. Không tự ý viết lại lịch sử Git dùng chung khi chưa được người dùng xác nhận.

## Bảo mật trong ứng dụng
- Không nhúng GitHub Token vào frontend/client `vocalis-settings.exe`.
- Khi repository là `PRIVATE`, không ép người dùng đăng nhập GitHub để xem thông báo cập nhật.
- Không render HTML/Markdown chưa được làm sạch trong UI.
- Không dùng dữ liệu thật của người dùng để kiểm thử tự động.
