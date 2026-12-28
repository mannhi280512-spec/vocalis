use std::ptr::copy_nonoverlapping;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, RegisterClipboardFormatW,
    SetClipboardData,
};
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows::core::w;

use crate::error::InputError;
use crate::traits::ClipboardAccess;

const CF_UNICODETEXT_ID: u32 = 13;

/// RAII guard đảm bảo `CloseClipboard()` luôn chạy khi `Drop` kể cả khi trả lỗi sớm.
struct ClipboardGuard;

impl ClipboardGuard {
    fn open_with_retry() -> Result<Self, InputError> {
        for attempt in 0..10 {
            // SAFETY: Mở clipboard ở phạm vi process (`None`), được đóng trong `Drop`.
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Ok(Self);
            }
            if attempt < 9 {
                thread::sleep(Duration::from_millis(20));
            }
        }
        Err(InputError::Clipboard(
            "Không mở được clipboard sau 10 lần thử (bị ứng dụng khác giữ)".to_string(),
        ))
    }
}

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        // SAFETY: Khớp 1-1 với `OpenClipboard` thành công trong `ClipboardGuard::open_with_retry`.
        let _ = unsafe { CloseClipboard() };
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct WinClipboard;

impl WinClipboard {
    fn read_unicode_locked() -> Option<String> {
        // SAFETY: Clipboard đang mở bởi `ClipboardGuard`.
        let handle = unsafe { GetClipboardData(CF_UNICODETEXT_ID) }.ok()?;
        let hmem = HGLOBAL(handle.0);
        // SAFETY: `hmem` là handle dữ liệu `CF_UNICODETEXT` do hệ thống quản lý trong khi clipboard đang mở.
        let ptr = unsafe { GlobalLock(hmem) } as *const u16;
        if ptr.is_null() {
            return None;
        }
        let mut len = 0usize;
        // SAFETY: Dữ liệu `CF_UNICODETEXT` kết thúc bằng ký tự NUL UTF-16 (`0u16`).
        unsafe {
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let slice = std::slice::from_raw_parts(ptr, len);
            let text = String::from_utf16_lossy(slice);
            let _ = GlobalUnlock(hmem);
            Some(text)
        }
    }

    fn write_unicode_locked(text: &str, exclude_history: bool) -> Result<(), InputError> {
        // SAFETY: Clipboard đang mở bởi `ClipboardGuard`.
        unsafe { EmptyClipboard() }
            .map_err(|e| InputError::Clipboard(format!("EmptyClipboard failed: {e}")))?;

        let mut wide: Vec<u16> = text.encode_utf16().collect();
        wide.push(0);
        let byte_len = wide.len() * std::mem::size_of::<u16>();

        // SAFETY: Cấp phát khối nhớ `GMEM_MOVEABLE` cho Win32 clipboard.
        let hmem = unsafe { GlobalAlloc(GMEM_MOVEABLE, byte_len) }
            .map_err(|e| InputError::Clipboard(format!("GlobalAlloc failed: {e}")))?;
        let ptr = unsafe { GlobalLock(hmem) } as *mut u16;
        if ptr.is_null() {
            // SAFETY: Giải phóng `hmem` vì chưa bàn giao cho clipboard.
            let _ = unsafe { GlobalFree(Some(hmem)) };
            return Err(InputError::Clipboard(
                "GlobalLock returned null".to_string(),
            ));
        }
        // SAFETY: `ptr` trỏ tới ít nhất `wide.len()` phần tử `u16` không chồng lấn.
        unsafe {
            copy_nonoverlapping(wide.as_ptr(), ptr, wide.len());
            let _ = GlobalUnlock(hmem);
        }

        // SAFETY: Bàn giao quyền sở hữu `hmem` cho hệ thống nếu `SetClipboardData` thành công.
        if let Err(e) = unsafe { SetClipboardData(CF_UNICODETEXT_ID, Some(HANDLE(hmem.0))) } {
            let _ = unsafe { GlobalFree(Some(hmem)) };
            return Err(InputError::Clipboard(format!(
                "SetClipboardData failed: {e}"
            )));
        }

        if exclude_history {
            // Đánh dấu không lưu vào Clipboard History (Win+V) của người dùng (mục 5.2).
            for fmt_name in [
                w!("ExcludeClipboardContentFromMonitorProcessing"),
                w!("CanIncludeInClipboardHistory"),
            ] {
                // SAFETY: Đăng ký format chuẩn của Windows bằng chuỗi UTF-16 hợp lệ.
                let fmt = unsafe { RegisterClipboardFormatW(fmt_name) };
                if fmt != 0
                    && let Ok(flag_mem) = unsafe { GlobalAlloc(GMEM_MOVEABLE, 4) }
                {
                    let fptr = unsafe { GlobalLock(flag_mem) } as *mut u32;
                    if !fptr.is_null() {
                        // SAFETY: Ghi 4 byte giá trị 0 (DWORD) vào vùng nhớ vừa cấp phát.
                        unsafe {
                            *fptr = 0;
                            let _ = GlobalUnlock(flag_mem);
                        }
                        if unsafe { SetClipboardData(fmt, Some(HANDLE(flag_mem.0))) }.is_err() {
                            let _ = unsafe { GlobalFree(Some(flag_mem)) };
                        }
                    } else {
                        let _ = unsafe { GlobalFree(Some(flag_mem)) };
                    }
                }
            }
        }

        Ok(())
    }
}

impl ClipboardAccess for WinClipboard {
    fn get_unicode_text(&mut self) -> Result<Option<String>, InputError> {
        let _guard = ClipboardGuard::open_with_retry()?;
        Ok(Self::read_unicode_locked())
    }

    fn set_unicode_text_excluded(&mut self, text: &str) -> Result<(), InputError> {
        let _guard = ClipboardGuard::open_with_retry()?;
        Self::write_unicode_locked(text, true)
    }
}
