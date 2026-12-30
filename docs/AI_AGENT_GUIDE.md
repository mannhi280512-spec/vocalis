# Hướng dẫn sử dụng AI Agent trên Antigravity (AI_AGENT_GUIDE.md)

## Kiểm tra quy tắc AI đang hoạt động
Dự án sử dụng cơ chế quy tắc gốc của Google Antigravity:
- `AGENTS.md` (gốc repository — tự động kích hoạt `Always On`).
- `.agents/rules/development.md`
- `.agents/rules/github-sync.md`
- `.agents/rules/versioning.md`
- `.agents/rules/security.md`
- `.agents/rules/release.md`

Để kiểm chứng trong một phiên làm việc mới:
1. Mở `C:\dev\vocalis` làm active workspace.
2. Hỏi AI: *"Tóm tắt quy tắc Git, versioning và offline của dự án này."*
3. AI phải trả lời đúng: làm việc trên `dev/<github-username>`, giữ `vocalis.exe` 100% offline, dùng Conventional Commits, ghi chú `.changes/` và không push trực tiếp lên `main`.

## Cách tương tác hiệu quả
- Yêu cầu tính năng/sửa lỗi bình thường → AI tự thực hiện chu trình 18 bước (kiểm tra → sửa → test → build → ghi chú `.changes/` → commit → push nhánh cá nhân → tạo PR).
- Nếu bạn **chưa muốn push** hoặc chỉ muốn thử nghiệm/phân tích, hãy ghi rõ trong prompt (*"chưa push"*, *"chỉ phân tích"*). AI sẽ tuân thủ.
