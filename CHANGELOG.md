# LỊCH SỬ CẬP NHẬT

Tất cả các thay đổi đáng chú ý của **Vocalis** được ghi nhận tại đây theo chuẩn [Semantic Versioning 2.0.0](https://semver.org/).

## 🚀 v0.1.0 — 30/12/2026

### ✨ Tính năng mới
- Điều khiển máy tính bằng giọng nói 100% offline song ngữ Việt–Anh (Vosk/Kaldi).
- Đọc chính tả tiếng Việt có dấu bằng Whisper.cpp / VinAI PhoWhisper.
- Giao diện Cài đặt Material 3 Expressive & Liquid Glass hỗ trợ trợ năng (AccessKit).
- Hệ thống Dynamic Island Status Bar và Mouse Grid overlay trên Windows.

### 🛠️ Cải tiến
- Tối ưu hiệu năng release (LTO, AVX2/FMA/F16C) và EcoQoS.
- Tích hợp hệ thống tự động hóa Git, CI/CD, Semantic Versioning và kiểm tra cập nhật.

### 🔒 Bảo mật
- Tiến trình chính `vocalis.exe` không chứa thư viện HTTP/TLS và không gửi telemetry.
- Quét secret và bảo vệ cấu hình nhạy cảm trong quy trình Git/CI.
