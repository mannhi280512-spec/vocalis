use std::ffi::c_void;
use std::path::Path;

use windows::Win32::Foundation::HANDLE;
use windows::Win32::Security::{
    GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
    TOKEN_QUERY, TokenIntegrityLevel, TokenUIAccess,
};
use windows::Win32::System::StationsAndDesktops::{
    CloseDesktop, DESKTOP_ACCESS_FLAGS, GetUserObjectInformationW, HDESK, OpenInputDesktop,
    UOI_NAME,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
use windows::core::PWSTR;

use crate::traits::{ForegroundInfo, ForegroundProbe};
use crate::win::OwnedHandle;

struct DesktopGuard(HDESK);

impl Drop for DesktopGuard {
    fn drop(&mut self) {
        // SAFETY: `self.0` là HDESK hợp lệ nhận từ `OpenInputDesktop`.
        let _ = unsafe { CloseDesktop(self.0) };
    }
}

/// Kiểm tra tiến trình Windows foreground: integrity level (UIPI), `TokenUIAccess`, Secure Desktop và tên `.exe`.
#[derive(Debug, Clone, Copy)]
pub struct WinForegroundProbe {
    self_integrity: u32,
    has_ui_access: bool,
}

impl Default for WinForegroundProbe {
    fn default() -> Self {
        Self::new()
    }
}

impl WinForegroundProbe {
    #[must_use]
    pub fn new() -> Self {
        // SAFETY: `GetCurrentProcess` trả pseudo-handle hợp lệ, không cần đóng.
        let self_integrity =
            unsafe { query_process_integrity(GetCurrentProcess()) }.unwrap_or(0x2000);
        // SAFETY: Kiểm tra cờ `TokenUIAccess` của tiến trình hiện tại (manifest `uiAccess="true"`).
        let has_ui_access = unsafe { query_process_ui_access(GetCurrentProcess()) };
        Self {
            self_integrity,
            has_ui_access,
        }
    }

    /// Trả về nhãn mô tả quyền thực thi hiện tại (`uiAccess`, `Administrator`, hoặc `Standard`).
    #[must_use]
    pub const fn privilege_label(&self) -> &'static str {
        if self.has_ui_access {
            "uiAccess"
        } else if self.self_integrity >= 0x3000 {
            "Administrator"
        } else {
            "Standard (asInvoker)"
        }
    }
}

impl ForegroundProbe for WinForegroundProbe {
    fn inspect(&self) -> ForegroundInfo {
        if is_secure_desktop() {
            return ForegroundInfo {
                window_handle: 0,
                exe_name: None,
                is_elevated_above_self: false,
                is_secure_desktop: true,
            };
        }

        // SAFETY: Truy vấn HWND foreground hiện tại.
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return ForegroundInfo {
                window_handle: 0,
                exe_name: None,
                is_elevated_above_self: false,
                is_secure_desktop: false,
            };
        }

        let mut pid = 0u32;
        // SAFETY: `hwnd` hợp lệ, `&mut pid` là con trỏ stack hợp lệ.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
        }

        let mut exe_name = None;
        let mut is_elevated_above_self = false;

        if pid != 0 {
            // SAFETY: Mở tiến trình chỉ với quyền `PROCESS_QUERY_LIMITED_INFORMATION` và bọc bằng `OwnedHandle`.
            if let Ok(raw_proc) =
                unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) }
                && let Some(proc_handle) = OwnedHandle::new(raw_proc)
            {
                exe_name = query_exe_basename(proc_handle.0);
                // Khi Vocalis có `uiAccess="true"`, Windows cho phép gửi input tới cửa sổ High integrity.
                if !self.has_ui_access
                    && let Some(target_rid) = unsafe { query_process_integrity(proc_handle.0) }
                {
                    is_elevated_above_self = target_rid > self.self_integrity;
                }
            }
        }

        ForegroundInfo {
            window_handle: hwnd.0 as isize,
            exe_name,
            is_elevated_above_self,
            is_secure_desktop: false,
        }
    }
}

fn is_secure_desktop() -> bool {
    // SAFETY: Mở desktop đầu vào hiện tại để kiểm tra tên (`"Default"` hay không).
    let Ok(desk) =
        (unsafe { OpenInputDesktop(Default::default(), false, DESKTOP_ACCESS_FLAGS(0x0001)) })
    else {
        // Khi đang ở UAC / Lock Screen, tiến trình thường không mở được input desktop -> coi là Secure Desktop.
        return true;
    };
    let _guard = DesktopGuard(desk);

    let mut buf = [0u16; 128];
    let mut needed = 0u32;
    // SAFETY: Truyền buffer UTF-16 đủ lớn và biến `needed` hợp lệ.
    let ok = unsafe {
        GetUserObjectInformationW(
            HANDLE(desk.0),
            UOI_NAME,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            (buf.len() * 2) as u32,
            Some(&mut needed),
        )
    };
    if ok.is_err() {
        return true;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    let name = String::from_utf16_lossy(&buf[..len]);
    !name.eq_ignore_ascii_case("Default")
}

fn query_exe_basename(process: HANDLE) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut size = buf.len() as u32;
    // SAFETY: `process` có quyền `PROCESS_QUERY_LIMITED_INFORMATION`, `buf` dài `size` ký tự UTF-16.
    unsafe {
        QueryFullProcessImageNameW(
            process,
            PROCESS_NAME_FORMAT(0),
            PWSTR(buf.as_mut_ptr()),
            &mut size,
        )
    }
    .ok()?;
    let full = String::from_utf16_lossy(&buf[..size as usize]);
    Path::new(&full)
        .file_name()
        .and_then(|s| s.to_str())
        .map(str::to_string)
}

/// # Safety
/// `process` phải là HANDLE tiến trình hợp lệ có quyền truy vấn token.
unsafe fn query_process_integrity(process: HANDLE) -> Option<u32> {
    let mut raw_token = HANDLE::default();
    // SAFETY: Caller đảm bảo `process` hợp lệ; token mở ra được bọc `OwnedHandle`.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw_token) }.ok()?;
    let token = OwnedHandle::new(raw_token)?;

    let mut needed = 0u32;
    // SAFETY: Lần gọi đầu truy vấn kích thước buffer cần thiết cho `TokenIntegrityLevel`.
    let _ = unsafe { GetTokenInformation(token.0, TokenIntegrityLevel, None, 0, &mut needed) };
    if needed == 0 {
        return None;
    }

    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` có kích thước đúng `needed` byte.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenIntegrityLevel,
            Some(buf.as_mut_ptr().cast::<c_void>()),
            needed,
            &mut needed,
        )
    }
    .ok()?;

    // SAFETY: `GetTokenInformation` với `TokenIntegrityLevel` ghi cấu trúc `TOKEN_MANDATORY_LABEL` hợp lệ vào đầu `buf`.
    let label = unsafe { &*(buf.as_ptr().cast::<TOKEN_MANDATORY_LABEL>()) };
    let sid = label.Label.Sid;
    if sid.0.is_null() {
        return None;
    }
    // SAFETY: `sid` hợp lệ và thuộc `buf` còn sống trong hàm này.
    let count_ptr = unsafe { GetSidSubAuthorityCount(sid) };
    if count_ptr.is_null() {
        return None;
    }
    let count = unsafe { *count_ptr };
    if count == 0 {
        return None;
    }
    // SAFETY: `count - 1` là chỉ số sub-authority cuối cùng (chứa Integrity RID).
    let rid_ptr = unsafe { GetSidSubAuthority(sid, u32::from(count - 1)) };
    if rid_ptr.is_null() {
        return None;
    }
    Some(unsafe { *rid_ptr })
}

/// # Safety
/// `process` phải là HANDLE tiến trình hợp lệ có quyền truy vấn token.
unsafe fn query_process_ui_access(process: HANDLE) -> bool {
    let mut raw_token = HANDLE::default();
    // SAFETY: Caller đảm bảo `process` hợp lệ; token mở ra được bọc `OwnedHandle`.
    if unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut raw_token) }.is_err() {
        return false;
    }
    let Some(token) = OwnedHandle::new(raw_token) else {
        return false;
    };
    let mut ui_access: u32 = 0;
    let mut returned: u32 = 0;
    // SAFETY: `TokenUIAccess` ghi giá trị `DWORD` (4 byte) vào `ui_access`.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUIAccess,
            Some((&mut ui_access as *mut u32).cast::<c_void>()),
            std::mem::size_of::<u32>() as u32,
            &mut returned,
        )
    };
    ok.is_ok() && ui_access != 0
}
