# Chính sách bảo mật (SECURITY.md)

## Kiến trúc bảo vệ quyền riêng tư của Vocalis
- Tiến trình chính `vocalis.exe` hoạt động **100% offline**: không chứa thư viện HTTP/TLS, không gửi telemetry, không lưu âm thanh người dùng trừ khi bật rõ cờ debug.
- Cửa sổ Cài đặt (`vocalis-settings.exe`) chỉ kết nối HTTPS khi người dùng chủ động tải model hoặc cấu hình nguồn cập nhật công khai qua `VOCALIS_UPDATE_FEED_URL`.
- Không bao giờ nhúng GitHub Token hoặc thông tin xác thực vào mã nguồn hay binary phát hành.

## Dữ liệu bị cấm commit lên GitHub
- `.env`, khóa bí mật (`*.pem`, `*.key`, `*.pfx`, `*.p12`), API keys, access tokens.
- File ghi âm cá nhân (`*.local.wav`), model nặng (`models/`, `*.bin`), logs chứa dữ liệu nhạy cảm.
- Bản sao lưu (`/backups/`, `*.bak`), build output (`/target`, `/dist`, `*.exe`).

## Báo cáo lỗ hổng bảo mật
Không mở Public Issue cho lỗ hổng bảo mật nghiêm trọng. Hãy liên hệ trực tiếp với chủ sở hữu repository để xử lý riêng tư.
Nếu phát hiện bí mật lỡ bị commit, thu hồi khóa (rotate) ngay lập tức và tham khảo [docs/ROLLBACK.md](docs/ROLLBACK.md).
