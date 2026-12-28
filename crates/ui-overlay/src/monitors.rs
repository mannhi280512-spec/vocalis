//! Liệt kê màn hình vật lý (Per-Monitor V2 DPI, hỗ trợ màn hình tọa độ âm bên trái).

use crate::grid::RectPx;

/// Thông tin hình học vật lý của một màn hình.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MonitorInfo {
    /// Chỉ số 1-based dùng cho lệnh `"màn hình {n}"` / `"monitor {n}"`.
    pub index: u32,
    pub rect: RectPx,
    pub work_rect: RectPx,
    pub dpi: u32,
    pub is_primary: bool,
}

/// Liệt kê toàn bộ màn hình hiện có (sắp xếp: màn hình chính trước, sau đó theo tọa độ trái → phải).
#[must_use]
pub fn enum_monitors() -> Vec<MonitorInfo> {
    #[cfg(windows)]
    {
        win_monitors::enum_monitors_win()
    }
    #[cfg(not(windows))]
    {
        vec![MonitorInfo {
            index: 1,
            rect: RectPx::new(0, 0, 1920, 1080),
            work_rect: RectPx::new(0, 0, 1920, 1040),
            dpi: 96,
            is_primary: true,
        }]
    }
}

/// Tìm màn hình đang chứa con trỏ chuột (hoặc màn hình chính nếu không xác định được).
#[must_use]
pub fn monitor_for_cursor(monitors: &[MonitorInfo]) -> MonitorInfo {
    #[cfg(windows)]
    {
        use windows::Win32::Foundation::POINT;
        use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;
        let mut pt = POINT::default();
        // SAFETY: `pt` là con trỏ stack hợp lệ.
        if unsafe { GetCursorPos(&mut pt) }.is_ok()
            && let Some(m) = monitors.iter().find(|m| m.rect.contains(pt.x, pt.y))
        {
            return *m;
        }
    }
    monitors
        .iter()
        .find(|m| m.is_primary)
        .or_else(|| monitors.first())
        .copied()
        .unwrap_or(MonitorInfo {
            index: 1,
            rect: RectPx::new(0, 0, 1920, 1080),
            work_rect: RectPx::new(0, 0, 1920, 1040),
            dpi: 96,
            is_primary: true,
        })
}

#[cfg(windows)]
mod win_monitors {
    use std::mem::size_of;

    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
    use windows::core::BOOL;

    use super::MonitorInfo;
    use crate::grid::RectPx;

    unsafe extern "system" fn enum_proc(
        hmon: HMONITOR,
        _hdc: HDC,
        _rect: *mut RECT,
        lparam: LPARAM,
    ) -> BOOL {
        // SAFETY: `lparam` trỏ tới `Vec<MonitorInfo>` được tạo trong `enum_monitors_win` và sống suốt lời gọi `EnumDisplayMonitors`.
        let list = unsafe { &mut *(lparam.0 as *mut Vec<MonitorInfo>) };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: `hmon` do Windows cung cấp; `info.cbSize` đã khởi tạo đúng.
        if unsafe { GetMonitorInfoW(hmon, &mut info) }.as_bool() {
            let mut dpi_x = 96u32;
            let mut dpi_y = 96u32;
            // SAFETY: `hmon` hợp lệ; `&mut dpi_x`/`&mut dpi_y` nằm trên stack.
            let _ = unsafe { GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
            let r = info.rcMonitor;
            let w = info.rcWork;
            list.push(MonitorInfo {
                index: 0,
                rect: RectPx::new(r.left, r.top, r.right, r.bottom),
                work_rect: RectPx::new(w.left, w.top, w.right, w.bottom),
                dpi: dpi_x.max(96),
                is_primary: (info.dwFlags & MONITORINFOF_PRIMARY) != 0,
            });
        }
        BOOL(1)
    }

    pub fn enum_monitors_win() -> Vec<MonitorInfo> {
        let mut list: Vec<MonitorInfo> = Vec::new();
        // SAFETY: Callback `enum_proc` chỉ ghi vào `list` đang sống trên stack trong suốt lời gọi đồng bộ này.
        let _ = unsafe {
            EnumDisplayMonitors(
                None,
                None,
                Some(enum_proc),
                LPARAM((&mut list as *mut Vec<MonitorInfo>) as isize),
            )
        };
        // Sắp xếp ổn định: primary trước, sau đó theo tọa độ trái -> phải, trên -> dưới.
        list.sort_by_key(|m| (!m.is_primary, m.rect.left, m.rect.top));
        for (i, m) in list.iter_mut().enumerate() {
            m.index = (i + 1) as u32;
        }
        list
    }
}
