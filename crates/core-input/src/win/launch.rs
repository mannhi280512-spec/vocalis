use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, w};

use crate::error::InputError;
use crate::traits::AppLauncher;

/// Mở ứng dụng an toàn qua `ShellExecuteW` (hỗ trợ `.exe`, `.lnk`, `shell:AppsFolder\<AUMID>`).
/// Chỉ chạy target đã khai báo trong `commands.toml`, không bao giờ ghép lệnh shell từ speech text.
#[derive(Debug, Default, Clone, Copy)]
pub struct WinAppLauncher;

fn to_wide_null(s: &str) -> Vec<u16> {
    let mut v: Vec<u16> = s.encode_utf16().collect();
    v.push(0);
    v
}

impl AppLauncher for WinAppLauncher {
    fn launch(
        &self,
        target: &str,
        args: &[String],
        working_dir: Option<&str>,
    ) -> Result<(), InputError> {
        let trimmed = target.trim();
        if trimmed.is_empty() {
            return Err(InputError::LaunchFailed {
                target: target.to_string(),
                reason: "Đường dẫn ứng dụng rỗng".to_string(),
            });
        }

        let target_w = to_wide_null(trimmed);
        let joined_args = if args.is_empty() {
            None
        } else {
            Some(to_wide_null(&args.join(" ")))
        };
        let work_w = working_dir.map(to_wide_null);

        let params_ptr = joined_args
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));
        let dir_ptr = work_w
            .as_ref()
            .map_or(PCWSTR::null(), |v| PCWSTR(v.as_ptr()));

        // SAFETY: Tất cả con trỏ `PCWSTR` đều kết thúc bằng NUL UTF-16 và còn sống suốt lời gọi `ShellExecuteW`.
        let hinst = unsafe {
            ShellExecuteW(
                None,
                w!("open"),
                PCWSTR(target_w.as_ptr()),
                params_ptr,
                dir_ptr,
                SW_SHOWNORMAL,
            )
        };

        // Theo tài liệu Win32, ShellExecuteW trả giá trị > 32 khi thành công.
        let code = hinst.0 as isize;
        if code <= 32 {
            return Err(InputError::LaunchFailed {
                target: trimmed.to_string(),
                reason: format!("ShellExecuteW trả mã lỗi {code}"),
            });
        }
        Ok(())
    }
}
