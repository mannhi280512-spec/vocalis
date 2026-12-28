//! Quản lý khởi động cùng Windows qua khóa Registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! (chỉ chạm vào HKCU khi người dùng chủ động bật tính năng trong Settings — mục 1.3).

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const VALUE_NAME: &str = "Vocalis";

/// Bật hoặc tắt tự khởi động cùng Windows cho `vocalis.exe` (chỉ HKCU của user hiện tại).
pub fn apply_autostart(enabled: bool) -> Result<(), String> {
    #[cfg(windows)]
    {
        win_autostart::set_enabled(enabled)
    }
    #[cfg(not(windows))]
    {
        let _ = enabled;
        Ok(())
    }
}

#[cfg(windows)]
mod win_autostart {
    use tracing::info;
    use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
    use windows::Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_SZ, RegCloseKey, RegDeleteValueW,
        RegOpenKeyExW, RegSetValueExW,
    };
    use windows::core::PCWSTR;

    use super::{RUN_SUBKEY, VALUE_NAME};

    struct OwnedHkey(HKEY);

    impl Drop for OwnedHkey {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: Đóng HKEY đã mở thành công bởi `RegOpenKeyExW`.
                let _ = unsafe { RegCloseKey(self.0) };
                self.0 = HKEY::default();
            }
        }
    }

    pub fn set_enabled(enabled: bool) -> Result<(), String> {
        let subkey_w: Vec<u16> = RUN_SUBKEY
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        let value_w: Vec<u16> = VALUE_NAME
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();

        let mut hkey = HKEY::default();
        // SAFETY: Mở khóa Run trong HKCU với quyền `KEY_SET_VALUE`; đóng tự động qua `OwnedHkey`.
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                PCWSTR(subkey_w.as_ptr()),
                Some(0),
                KEY_SET_VALUE,
                &mut hkey,
            )
        };
        if status.is_err() {
            return Err(format!("Không thể mở khóa HKCU\\{RUN_SUBKEY}: {status:?}"));
        }
        let guard = OwnedHkey(hkey);

        if enabled {
            let exe = std::env::current_exe().map_err(|e| format!("current_exe failed: {e}"))?;
            let cmd = format!("\"{}\"", exe.display());
            let cmd_w: Vec<u16> = cmd.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes: &[u8] = unsafe {
                // SAFETY: `cmd_w` là slice `u16` hợp lệ, chuyển đổi sang byte slice đúng độ dài.
                std::slice::from_raw_parts(cmd_w.as_ptr() as *const u8, cmd_w.len() * 2)
            };
            // SAFETY: Ghi giá trị `REG_SZ` kết thúc bằng NUL vào HKCU Run.
            let st = unsafe {
                RegSetValueExW(
                    guard.0,
                    PCWSTR(value_w.as_ptr()),
                    Some(0),
                    REG_SZ,
                    Some(bytes),
                )
            };
            if st.is_err() {
                return Err(format!("Không thể ghi khóa tự khởi động Vocalis: {st:?}"));
            }
            info!(cmd = %cmd, "Enabled start_with_windows in HKCU\\Run");
        } else {
            // SAFETY: Xóa giá trị nếu tồn tại; bỏ qua `ERROR_FILE_NOT_FOUND`.
            let st = unsafe { RegDeleteValueW(guard.0, PCWSTR(value_w.as_ptr())) };
            if st.is_err() && st != ERROR_FILE_NOT_FOUND {
                return Err(format!("Không thể xóa khóa tự khởi động Vocalis: {st:?}"));
            }
            info!("Disabled start_with_windows in HKCU\\Run");
        }
        Ok(())
    }
}
