//! Bọc tài nguyên Win32 bằng RAII để không bao giờ rò rỉ HWND, HDC, GDI object hoặc COM (mục 1.4).

#[cfg(windows)]
pub use win_raii::*;

#[cfg(windows)]
mod win_raii {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Gdi::{
        DeleteDC, DeleteObject, HDC, HGDIOBJ, ReleaseDC, SelectObject,
    };
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
    use windows::Win32::UI::WindowsAndMessaging::{
        DestroyIcon, DestroyMenu, DestroyWindow, HICON, HMENU,
    };

    /// RAII cho `HWND`: gọi `DestroyWindow` trong `Drop` trên chính UI thread sở hữu nó.
    pub struct OwnedHwnd(pub HWND);

    impl OwnedHwnd {
        #[must_use]
        pub fn hwnd(&self) -> HWND {
            self.0
        }
    }

    impl Drop for OwnedHwnd {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` là HWND hợp lệ được tạo và sở hữu độc quyền bởi UI thread hiện tại.
                let _ = unsafe { DestroyWindow(self.0) };
                self.0 = HWND::default();
            }
        }
    }

    /// RAII cho `HDC` lấy từ `GetDC(hwnd)`: gọi `ReleaseDC` trong `Drop`.
    pub struct ReleaseDcGuard {
        hwnd: HWND,
        hdc: HDC,
    }

    impl ReleaseDcGuard {
        #[must_use]
        pub fn new(hwnd: HWND, hdc: HDC) -> Option<Self> {
            if hdc.0.is_null() {
                None
            } else {
                Some(Self { hwnd, hdc })
            }
        }

        #[must_use]
        pub fn hdc(&self) -> HDC {
            self.hdc
        }
    }

    impl Drop for ReleaseDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.hdc` được lấy từ `GetDC(self.hwnd)` và chưa được giải phóng.
            let _ = unsafe { ReleaseDC(Some(self.hwnd), self.hdc) };
        }
    }

    /// RAII cho memory DC tạo từ `CreateCompatibleDC`: gọi `DeleteDC` trong `Drop`.
    pub struct DeleteDcGuard(pub HDC);

    impl DeleteDcGuard {
        #[must_use]
        pub fn new(hdc: HDC) -> Option<Self> {
            if hdc.0.is_null() {
                None
            } else {
                Some(Self(hdc))
            }
        }

        #[must_use]
        pub fn hdc(&self) -> HDC {
            self.0
        }
    }

    impl Drop for DeleteDcGuard {
        fn drop(&mut self) {
            // SAFETY: `self.0` là memory DC tạo từ `CreateCompatibleDC` chưa bị xóa.
            let _ = unsafe { DeleteDC(self.0) };
        }
    }

    /// RAII cho đối tượng GDI (`HPEN`, `HBRUSH`, `HFONT`, `HBITMAP`): gọi `DeleteObject` trong `Drop`.
    pub struct OwnedGdiObj(pub HGDIOBJ);

    impl OwnedGdiObj {
        #[must_use]
        pub fn new(obj: HGDIOBJ) -> Option<Self> {
            if obj.0.is_null() {
                None
            } else {
                Some(Self(obj))
            }
        }

        #[must_use]
        pub fn raw(&self) -> HGDIOBJ {
            self.0
        }
    }

    impl Drop for OwnedGdiObj {
        fn drop(&mut self) {
            // SAFETY: `self.0` là GDI object hợp lệ không còn đang được chọn trong bất kỳ DC nào
            // (các `SelectObjGuard` luôn drop trước `OwnedGdiObj` theo thứ tự LIFO của Rust).
            let _ = unsafe { DeleteObject(self.0) };
        }
    }

    /// RAII đảm bảo khôi phục `HGDIOBJ` cũ vào `HDC` trước khi object mới bị `DeleteObject`.
    pub struct SelectObjGuard {
        hdc: HDC,
        prev: HGDIOBJ,
    }

    impl SelectObjGuard {
        #[must_use]
        pub fn select(hdc: HDC, obj: HGDIOBJ) -> Self {
            // SAFETY: `hdc` và `obj` đều hợp lệ; `SelectObject` trả về object cũ cần khôi phục.
            let prev = unsafe { SelectObject(hdc, obj) };
            Self { hdc, prev }
        }
    }

    impl Drop for SelectObjGuard {
        fn drop(&mut self) {
            if !self.prev.0.is_null() {
                // SAFETY: Khôi phục object gốc vào `self.hdc` trước khi object tạm bị xóa.
                let _ = unsafe { SelectObject(self.hdc, self.prev) };
            }
        }
    }

    /// RAII cho COM STA trên UI thread (`CoUninitialize` trong `Drop`).
    pub struct ComStaGuard {
        initialized: bool,
    }

    impl ComStaGuard {
        #[must_use]
        pub fn init() -> Self {
            // SAFETY: Khởi tạo COM STA cho UI thread; chỉ gọi `CoUninitialize` khi thành công.
            let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            Self {
                initialized: hr.is_ok(),
            }
        }
    }

    impl Drop for ComStaGuard {
        fn drop(&mut self) {
            if self.initialized {
                // SAFETY: Khớp 1-1 với `CoInitializeEx` thành công trên cùng thread.
                unsafe { CoUninitialize() };
            }
        }
    }

    /// RAII cho `HICON`: gọi `DestroyIcon` trong `Drop`.
    pub struct OwnedHicon(pub HICON);

    impl OwnedHicon {
        #[must_use]
        pub fn handle(&self) -> HICON {
            self.0
        }
    }

    impl Drop for OwnedHicon {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` được tạo bởi `CreateIconFromResourceEx` và sở hữu độc quyền.
                let _ = unsafe { DestroyIcon(self.0) };
                self.0 = HICON::default();
            }
        }
    }

    /// RAII cho `HMENU`: gọi `DestroyMenu` trong `Drop`.
    pub struct OwnedHmenu(pub HMENU);

    impl OwnedHmenu {
        #[must_use]
        pub fn handle(&self) -> HMENU {
            self.0
        }
    }

    impl Drop for OwnedHmenu {
        fn drop(&mut self) {
            if !self.0.0.is_null() {
                // SAFETY: `self.0` được tạo bởi `CreatePopupMenu` và chưa gắn làm menu cửa sổ.
                let _ = unsafe { DestroyMenu(self.0) };
                self.0 = HMENU::default();
            }
        }
    }
}
