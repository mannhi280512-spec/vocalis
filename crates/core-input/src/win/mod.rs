pub mod clipboard;
pub mod ime_detect;
pub mod launch;
pub mod sendinput;
pub mod uipi;
pub mod unicode_text;

use windows::Win32::Foundation::{CloseHandle, HANDLE};

/// RAII wrapper đóng Win32 `HANDLE` trong `Drop` để không rò rỉ handle khi trả lỗi sớm.
pub(crate) struct OwnedHandle(pub HANDLE);

impl OwnedHandle {
    pub(crate) fn new(handle: HANDLE) -> Option<Self> {
        if handle.is_invalid() {
            None
        } else {
            Some(Self(handle))
        }
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: `self.0` là HANDLE hợp lệ được sở hữu độc quyền bởi `OwnedHandle`.
        let _ = unsafe { CloseHandle(self.0) };
    }
}
