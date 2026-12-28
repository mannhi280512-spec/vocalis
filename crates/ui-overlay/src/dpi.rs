//! Hỗ trợ DPI Per-Monitor V2, chuyển đổi màu RGB/COLORREF và kiểm tra Windows High Contrast.

/// Phân tích mã màu `#RRGGBB` thành Windows `COLORREF` (`0x00BBGGRR`).
#[must_use]
pub fn parse_hex_colorref(hex: &str, fallback: u32) -> u32 {
    let trimmed = hex.trim().trim_start_matches('#');
    if trimmed.len() != 6 {
        return fallback;
    }
    let Ok(r) = u32::from_str_radix(&trimmed[0..2], 16) else {
        return fallback;
    };
    let Ok(g) = u32::from_str_radix(&trimmed[2..4], 16) else {
        return fallback;
    };
    let Ok(b) = u32::from_str_radix(&trimmed[4..6], 16) else {
        return fallback;
    };
    (b << 16) | (g << 8) | r
}

/// Kích hoạt `PER_MONITOR_AWARE_V2` cho tiến trình hiện tại (nên gọi sớm ngay đầu `main`).
pub fn enable_per_monitor_v2() {
    #[cfg(windows)]
    {
        use windows::Win32::UI::HiDpi::{
            DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
        };
        // SAFETY: Đặt nhận thức DPI cho tiến trình hiện tại; an toàn ngay cả khi đã đặt qua manifest.
        let _ =
            unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    }
}

/// Kiểm tra Windows hiện có đang bật chế độ **High Contrast** hay không.
#[must_use]
pub fn is_system_high_contrast() -> bool {
    #[cfg(windows)]
    {
        use std::ffi::c_void;
        use std::mem::size_of;
        use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
        use windows::Win32::UI::WindowsAndMessaging::{
            SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
        };

        let mut hc = HIGHCONTRASTW {
            cbSize: size_of::<HIGHCONTRASTW>() as u32,
            ..Default::default()
        };
        // SAFETY: `hc.cbSize` đã đặt đúng kích thước `HIGHCONTRASTW`.
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                Some((&mut hc as *mut HIGHCONTRASTW).cast::<c_void>()),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
        };
        ok.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
    }
    #[cfg(not(windows))]
    {
        false
    }
}

/// Lấy số lượng GDI objects hiện đang mở của tiến trình (dùng trong `--selftest` kiểm chứng 0 rò rỉ GDI).
#[must_use]
pub fn current_gdi_object_count() -> u32 {
    #[cfg(windows)]
    {
        use windows::Win32::System::Threading::{
            GR_GDIOBJECTS, GetCurrentProcess, GetGuiResources,
        };
        // SAFETY: `GetCurrentProcess` trả pseudo-handle hợp lệ.
        unsafe { GetGuiResources(GetCurrentProcess(), GR_GDIOBJECTS) }
    }
    #[cfg(not(windows))]
    {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_to_bgr_colorref() {
        assert_eq!(parse_hex_colorref("#FFFF00", 0), 0x0000_FFFF); // Yellow -> R=FF, G=FF, B=00
        assert_eq!(parse_hex_colorref("#FF0000", 0), 0x0000_00FF); // Red
        assert_eq!(parse_hex_colorref("#0000FF", 0), 0x00FF_0000); // Blue
        assert_eq!(parse_hex_colorref("bad", 0x123456), 0x123456);
    }
}
