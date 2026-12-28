//! Đảm bảo chỉ có một phiên bản `vocalis.exe` chạy trên mỗi phiên người dùng Windows
//! thông qua Named Mutex (`CreateMutexW`). Lần chạy thứ 2 gửi IPC `OpenSettings` rồi thoát.

#[cfg(windows)]
pub use win_single::*;

#[cfg(not(windows))]
pub struct SingleInstanceGuard;

#[cfg(not(windows))]
impl SingleInstanceGuard {
    pub fn acquire(_user_sid: &str) -> Result<Option<Self>, String> {
        Ok(Some(Self))
    }
}

#[cfg(windows)]
mod win_single {
    use windows::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::PCWSTR;

    /// RAII cho Named Mutex toàn phiên người dùng (`Local\VocalisSingleInstance-<sid>`).
    pub struct SingleInstanceGuard {
        handle: HANDLE,
    }

    impl SingleInstanceGuard {
        /// Thử chiếm quyền instance chính.
        /// - Trả `Ok(Some(guard))` nếu đây là instance đầu tiên.
        /// - Trả `Ok(None)` nếu đã có instance khác đang chạy.
        pub fn acquire(user_sid: &str) -> Result<Option<Self>, String> {
            let clean: String = user_sid
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .collect();
            let name = format!("Local\\VocalisSingleInstance-{clean}");
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();

            // SAFETY: Tạo Named Mutex cục bộ cho phiên user hiện tại; `wide` kết thúc bằng NUL.
            let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
                .map_err(|e| format!("CreateMutexW failed: {e}"))?;

            // SAFETY: Đọc `GetLastError()` ngay sau `CreateMutexW` để phát hiện instance đã tồn tại.
            let already_exists = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            if already_exists {
                // SAFETY: Đóng handle vì không giữ quyền sở hữu instance chính.
                let _ = unsafe { CloseHandle(handle) };
                return Ok(None);
            }
            Ok(Some(Self { handle }))
        }
    }

    impl Drop for SingleInstanceGuard {
        fn drop(&mut self) {
            if !self.handle.is_invalid() {
                // SAFETY: Giải phóng handle mutex khi process kết thúc.
                let _ = unsafe { CloseHandle(self.handle) };
                self.handle = HANDLE::default();
            }
        }
    }
}
