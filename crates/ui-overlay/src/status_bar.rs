//! Thanh trạng thái dạng "pill" click-through, topmost, phản hồi đa giác quan (màu + biểu tượng + chữ).

use core_common::{Lang, MicStatus, ModeSummary};

/// Vị trí góc màn hình của Status Bar (đổi được bằng giọng nói).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPosition {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
}

impl OverlayPosition {
    #[must_use]
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "top-left" | "top_left" => Self::TopLeft,
            "bottom-right" | "bottom_right" => Self::BottomRight,
            "bottom-left" | "bottom_left" => Self::BottomLeft,
            _ => Self::TopRight,
        }
    }
}

/// Trạng thái hiển thị của Status Bar pill.
#[derive(Debug, Clone)]
pub struct StatusBarState {
    pub mode: ModeSummary,
    pub lang: Lang,
    pub partial: String,
    pub last_command: String,
    pub mic_status: MicStatus,
    pub position: OverlayPosition,
    pub scale: f32,
    pub high_contrast: bool,
    pub follow_system_hc: bool,
}

impl Default for StatusBarState {
    fn default() -> Self {
        Self {
            mode: ModeSummary::Sleeping,
            lang: Lang::Vi,
            partial: String::new(),
            last_command: String::new(),
            mic_status: MicStatus::Ok {
                device_name: String::new(),
            },
            position: OverlayPosition::TopRight,
            scale: 1.25,
            high_contrast: true,
            follow_system_hc: true,
        }
    }
}

#[cfg(windows)]
pub use win_status_bar::StatusBarWindow;

#[cfg(windows)]
mod win_status_bar {
    use std::mem::size_of;
    use std::panic::catch_unwind;

    use core_common::{MicStatus, ModeSummary};
    use tracing::error;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
        DT_LEFT, DT_SINGLELINE, DT_VCENTER, DrawTextW, EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION,
        FONT_OUTPUT_PRECISION, FONT_QUALITY, FW_BOLD, FW_NORMAL, FillRect, GetSysColor, HBRUSH,
        HGDIOBJ, InvalidateRect, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY, SetBkMode,
        SetTextColor, TRANSPARENT, UpdateWindow,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HWND_TOPMOST, KillTimer,
        LWA_ALPHA, LWA_COLORKEY, MA_NOACTIVATE, RegisterClassExW, SW_SHOWNOACTIVATE,
        SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT,
        WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::w;

    use super::{OverlayPosition, StatusBarState};
    use crate::dpi::is_system_high_contrast;
    use crate::error::UiError;
    use crate::monitors::MonitorInfo;
    use crate::raii::{DeleteDcGuard, OwnedGdiObj, OwnedHwnd, SelectObjGuard};

    const PILL_COLOR_KEY: COLORREF = COLORREF(0x00FF_00FF);
    const TIMER_FADE_LAST_CMD: usize = 101;
    const FADE_LAST_CMD_MS: u32 = 3_000;

    struct PillInner {
        state: StatusBarState,
        width: i32,
        height: i32,
        dpi: u32,
    }

    pub struct StatusBarWindow {
        hwnd: OwnedHwnd,
        monitor: MonitorInfo,
    }

    impl StatusBarWindow {
        pub fn create(initial: StatusBarState, monitor: MonitorInfo) -> Result<Self, UiError> {
            let class_name = w!("VocalisStatusBarClass");
            // SAFETY: Lấy HMODULE hiện tại.
            let hinst = unsafe { GetModuleHandleW(None) }
                .map_err(|e| UiError::WindowCreate(e.to_string()))?;

            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(pill_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            // SAFETY: Đăng ký lớp cửa sổ Status Bar.
            unsafe {
                let _ = RegisterClassExW(&wc);
            }

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            // SAFETY: Tạo cửa sổ popup click-through trên UI thread.
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("Vocalis Status"),
                    WS_POPUP,
                    0,
                    0,
                    320,
                    52,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                )
            }
            .map_err(|e| UiError::WindowCreate(e.to_string()))?;

            let inner = Box::new(PillInner {
                state: initial,
                width: 320,
                height: 52,
                dpi: monitor.dpi,
            });
            // SAFETY: Lưu state vào `GWLP_USERDATA`; sẽ giải phóng tại `WM_NCDESTROY`.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(inner) as isize);
                let _ =
                    SetLayeredWindowAttributes(hwnd, PILL_COLOR_KEY, 235, LWA_COLORKEY | LWA_ALPHA);
            }

            let mut me = Self {
                hwnd: OwnedHwnd(hwnd),
                monitor,
            };
            me.relayout_and_paint(false);
            Ok(me)
        }

        pub fn set_monitor(&mut self, monitor: MonitorInfo) {
            self.monitor = monitor;
            self.relayout_and_paint(false);
        }

        pub fn update(
            &mut self,
            mutator: impl FnOnce(&mut StatusBarState),
            reset_fade_timer: bool,
        ) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Truy cập `GWLP_USERDATA` trên chính UI thread sở hữu `hwnd`.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if !ptr.is_null() {
                    mutator(&mut (*ptr).state);
                }
            }
            self.relayout_and_paint(reset_fade_timer);
        }

        fn relayout_and_paint(&mut self, reset_fade_timer: bool) {
            let hwnd = self.hwnd.hwnd();
            let dpi_scale = (self.monitor.dpi as f32 / 96.0).max(1.0);

            // SAFETY: Cập nhật kích thước, vị trí góc màn hình và timer trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if ptr.is_null() {
                    return;
                }
                let inner = &mut *ptr;
                inner.dpi = self.monitor.dpi;
                let s = inner.state.scale.clamp(0.8, 2.5) * dpi_scale;
                let has_sub =
                    !inner.state.partial.is_empty() || !inner.state.last_command.is_empty();
                let w = (330.0 * s).round() as i32;
                let h = (if has_sub { 64.0 } else { 42.0 } * s).round() as i32;
                inner.width = w;
                inner.height = h;

                let margin = (16.0 * dpi_scale).round() as i32;
                let work = self.monitor.work_rect;
                let (x, y) = match inner.state.position {
                    OverlayPosition::TopRight => (work.right - w - margin, work.top + margin),
                    OverlayPosition::TopLeft => (work.left + margin, work.top + margin),
                    OverlayPosition::BottomRight => {
                        (work.right - w - margin, work.bottom - h - margin)
                    }
                    OverlayPosition::BottomLeft => (work.left + margin, work.bottom - h - margin),
                };

                if reset_fade_timer {
                    let _ = SetTimer(Some(hwnd), TIMER_FADE_LAST_CMD, FADE_LAST_CMD_MS, None);
                }

                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                let _ = InvalidateRect(Some(hwnd), None, false);
                let _ = UpdateWindow(hwnd);
            }
        }
    }

    unsafe extern "system" fn pill_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let result = catch_unwind(|| match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_TIMER => {
                if wparam.0 == TIMER_FADE_LAST_CMD {
                    // SAFETY: Xóa dòng lệnh cuối sau 3 giây trên UI thread.
                    unsafe {
                        let _ = KillTimer(Some(hwnd), TIMER_FADE_LAST_CMD);
                        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                        if !ptr.is_null() {
                            (*ptr).state.last_command.clear();
                        }
                        let _ = InvalidateRect(Some(hwnd), None, false);
                    }
                }
                LRESULT(0)
            }
            WM_PAINT => {
                // SAFETY: Vẽ Status Bar trong `WM_PAINT` trên UI thread.
                unsafe { paint_pill(hwnd) };
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: Giải phóng `PillInner` đúng một lần khi cửa sổ bị hủy.
                unsafe {
                    let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut PillInner;
                    if !ptr.is_null() {
                        drop(Box::from_raw(ptr));
                    }
                    DefWindowProcW(hwnd, msg, wparam, lparam)
                }
            }
            // SAFETY: Mặc định về `DefWindowProcW`.
            _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
        });

        match result {
            Ok(res) => res,
            Err(_) => {
                error!("Panic caught inside pill_wnd_proc");
                // SAFETY: Fallback an toàn.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    /// # Safety
    /// Chỉ gọi trong `WM_PAINT` trên UI thread sở hữu `hwnd`.
    unsafe fn paint_pill(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: Cặp `BeginPaint` / `EndPaint`.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.0.is_null() {
            return;
        }

        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const PillInner;
        if !ptr.is_null() {
            let inner = unsafe { &*ptr };
            let w = inner.width.max(1);
            let h = inner.height.max(1);
            let s = inner.state.scale.clamp(0.8, 2.5) * (inner.dpi as f32 / 96.0).max(1.0);

            if let Some(mem_dc) = DeleteDcGuard::new(unsafe { CreateCompatibleDC(Some(hdc)) })
                && let Some(bmp) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateCompatibleBitmap(hdc, w, h) }.0))
            {
                let _sel_bmp = SelectObjGuard::select(mem_dc.hdc(), bmp.raw());
                if let Some(key_br) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateSolidBrush(PILL_COLOR_KEY) }.0))
                {
                    let full = RECT {
                        left: 0,
                        top: 0,
                        right: w,
                        bottom: h,
                    };
                    unsafe { FillRect(mem_dc.hdc(), &full, HBRUSH(key_br.raw().0)) };
                }

                // Phản hồi đa giác quan: biểu tượng + nhãn chữ + màu phân biệt theo chế độ.
                let (icon, label, accent_bgr) = match inner.state.mode {
                    ModeSummary::Sleeping => ("ZZZ", "Ngủ", 0x0080_8080),
                    ModeSummary::Command => ("MIC", "Đang nghe lệnh", 0x0000_D040),
                    ModeSummary::Dictation => ("GÕ ", "Đang đọc chính tả", 0x00FF_9020),
                    ModeSummary::Grid => ("⊞ ", "Lưới chuột", 0x0000_D8FF),
                    ModeSummary::Confirm => ("⚠ ", "Chờ xác nhận", 0x0000_55FF),
                    ModeSummary::Paused => ("❚❚", "Tạm dừng micro", 0x0040_40D0),
                };

                let (bg_col, fg_col, border_col) =
                    if inner.state.follow_system_hc && is_system_high_contrast() {
                        unsafe {
                            (
                                COLORREF(GetSysColor(COLOR_WINDOW)),
                                COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                                COLORREF(GetSysColor(COLOR_HIGHLIGHT)),
                            )
                        }
                    } else if inner.state.high_contrast {
                        (
                            COLORREF(0x0010_1010),
                            COLORREF(0x00FF_FFFF),
                            COLORREF(accent_bgr),
                        )
                    } else {
                        (
                            COLORREF(0x0024_2424),
                            COLORREF(0x00F5_F5F5),
                            COLORREF(accent_bgr),
                        )
                    };

                if let Some(bg_br) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateSolidBrush(bg_col) }.0))
                    && let Some(pen) = OwnedGdiObj::new(HGDIOBJ(
                        unsafe {
                            CreatePen(PS_SOLID, (2.0 * s).round().max(2.0) as i32, border_col)
                        }
                        .0,
                    ))
                {
                    let _sb = SelectObjGuard::select(mem_dc.hdc(), bg_br.raw());
                    let _sp = SelectObjGuard::select(mem_dc.hdc(), pen.raw());
                    let radius = (18.0 * s).round() as i32;
                    unsafe {
                        let _ = RoundRect(mem_dc.hdc(), 1, 1, w - 1, h - 1, radius, radius);
                    }
                }

                let mic_badge = match &inner.state.mic_status {
                    MicStatus::Ok { .. } => "",
                    MicStatus::Reconnecting { .. } => " [MẤT MIC]",
                    MicStatus::PrivacyBlocked => " [MIC BỊ CHẶN]",
                    MicStatus::Paused => " [TẮT MIC]",
                };

                let header = format!(
                    "[{icon}] {label} · {}{mic_badge}",
                    inner.state.lang.as_code().to_uppercase()
                );

                let font_main_px = (15.0 * s).round().max(13.0) as i32;
                let font_main = OwnedGdiObj::new(HGDIOBJ(
                    unsafe {
                        CreateFontW(
                            -font_main_px,
                            0,
                            0,
                            0,
                            FW_BOLD.0 as i32,
                            0,
                            0,
                            0,
                            FONT_CHARSET(1),
                            FONT_OUTPUT_PRECISION(0),
                            FONT_CLIP_PRECISION(0),
                            FONT_QUALITY(5),
                            0,
                            w!("Segoe UI"),
                        )
                    }
                    .0,
                ));

                unsafe {
                    SetBkMode(mem_dc.hdc(), TRANSPARENT);
                    SetTextColor(
                        mem_dc.hdc(),
                        if inner.state.follow_system_hc && is_system_high_contrast() {
                            COLORREF(GetSysColor(COLOR_HIGHLIGHTTEXT))
                        } else {
                            fg_col
                        },
                    );
                }

                let pad = (12.0 * s).round() as i32;
                let mut hdr_rect = RECT {
                    left: pad,
                    top: (6.0 * s).round() as i32,
                    right: w - pad,
                    bottom: (34.0 * s).round() as i32,
                };
                if let Some(ref fm) = font_main {
                    let _sf = SelectObjGuard::select(mem_dc.hdc(), fm.raw());
                    let mut wide: Vec<u16> = header.encode_utf16().collect();
                    unsafe {
                        SetTextColor(mem_dc.hdc(), fg_col);
                        DrawTextW(
                            mem_dc.hdc(),
                            &mut wide,
                            &mut hdr_rect,
                            DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                }

                let sub_text = if !inner.state.partial.is_empty() {
                    format!("… {}", inner.state.partial)
                } else if !inner.state.last_command.is_empty() {
                    format!("✓ {}", inner.state.last_command)
                } else {
                    String::new()
                };

                if !sub_text.is_empty() {
                    let font_sub_px = (13.0 * s).round().max(11.0) as i32;
                    let font_sub = OwnedGdiObj::new(HGDIOBJ(
                        unsafe {
                            CreateFontW(
                                -font_sub_px,
                                0,
                                0,
                                0,
                                FW_NORMAL.0 as i32,
                                0,
                                0,
                                0,
                                FONT_CHARSET(1),
                                FONT_OUTPUT_PRECISION(0),
                                FONT_CLIP_PRECISION(0),
                                FONT_QUALITY(5),
                                0,
                                w!("Segoe UI"),
                            )
                        }
                        .0,
                    ));
                    if let Some(ref fs) = font_sub {
                        let _sf = SelectObjGuard::select(mem_dc.hdc(), fs.raw());
                        let mut sub_rect = RECT {
                            left: pad,
                            top: (34.0 * s).round() as i32,
                            right: w - pad,
                            bottom: h - (6.0 * s).round() as i32,
                        };
                        let mut wide: Vec<u16> = sub_text.encode_utf16().collect();
                        unsafe {
                            SetTextColor(mem_dc.hdc(), border_col);
                            DrawTextW(
                                mem_dc.hdc(),
                                &mut wide,
                                &mut sub_rect,
                                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
                            );
                        }
                    }
                }

                unsafe {
                    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc.hdc()), 0, 0, SRCCOPY);
                }
            }
        }

        // SAFETY: Kết thúc `WM_PAINT`.
        unsafe {
            let _ = EndPaint(hwnd, &ps);
        }
    }
}
