//! Thanh trạng thái dạng "pill" Liquid Glass click-through, topmost, phản hồi đa giác quan
//! (màu + chấm trạng thái + biểu tượng + chữ).
//! Tự động chuyển về màu đặc tương phản cao (opaque 255) khi Windows bật High Contrast.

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

/// Giao diện của Status Bar pill (đồng bộ với Settings & tự về màu đặc khi Windows bật High Contrast).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayTheme {
    LiquidGlassDark,
    LiquidGlassLight,
    HighContrast,
}

impl OverlayTheme {
    #[must_use]
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "liquid-glass-light" | "liquid_glass_light" | "light-expressive" | "light" => {
                Self::LiquidGlassLight
            }
            "high-contrast" | "high_contrast" | "hc" => Self::HighContrast,
            _ => Self::LiquidGlassDark,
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
    pub theme: OverlayTheme,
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
            theme: OverlayTheme::LiquidGlassDark,
            high_contrast: true,
            follow_system_hc: true,
        }
    }
}

/// Chuyển bộ màu RGB sang định dạng `COLORREF` của Win32 (`0x00BBGGRR`).
#[must_use]
const fn rgb_bgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

/// Bộ màu & độ trong suốt đã tính sẵn cho Status Bar (thuần logic, test được mọi OS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PillVisuals {
    alpha: u8,
    bg_bgr: u32,
    fg_bgr: u32,
    sub_bgr: u32,
    border_bgr: u32,
    specular_bgr: Option<u32>,
    accent_bgr: u32,
    border_px: i32,
    solid_high_contrast: bool,
}

#[must_use]
fn mode_descriptor(mode: ModeSummary, light_glass: bool) -> (&'static str, &'static str, u32) {
    match mode {
        ModeSummary::Sleeping => (
            "ZZZ",
            "Ngủ",
            if light_glass {
                rgb_bgr(110, 122, 144)
            } else {
                rgb_bgr(148, 163, 188)
            },
        ),
        ModeSummary::Command => (
            "MIC",
            "Đang nghe lệnh",
            if light_glass {
                rgb_bgr(18, 156, 78)
            } else {
                rgb_bgr(74, 232, 140)
            },
        ),
        ModeSummary::Dictation => (
            "GÕ ",
            "Đang đọc chính tả",
            if light_glass {
                rgb_bgr(24, 114, 236)
            } else {
                rgb_bgr(104, 184, 255)
            },
        ),
        ModeSummary::Grid => (
            "⊞ ",
            "Lưới chuột",
            if light_glass {
                rgb_bgr(202, 124, 0)
            } else {
                rgb_bgr(255, 212, 72)
            },
        ),
        ModeSummary::Confirm => (
            "⚠ ",
            "Chờ xác nhận",
            if light_glass {
                rgb_bgr(216, 68, 22)
            } else {
                rgb_bgr(255, 134, 76)
            },
        ),
        ModeSummary::Paused => (
            "❚❚",
            "Tạm dừng micro",
            if light_glass {
                rgb_bgr(206, 44, 58)
            } else {
                rgb_bgr(255, 108, 120)
            },
        ),
    }
}

#[must_use]
fn resolve_pill_visuals(
    state: &StatusBarState,
    system_hc: bool,
    sys_colors: Option<(u32, u32, u32)>,
) -> PillVisuals {
    let is_light = state.theme == OverlayTheme::LiquidGlassLight;
    let (_, _, accent_bgr) = mode_descriptor(state.mode, is_light);

    // Ưu tiên tuyệt đối: khi Windows bật High Contrast -> màu đặc (opaque 255) theo hệ thống.
    if state.follow_system_hc && system_hc {
        let (win_bg, win_fg, win_hl) = sys_colors.unwrap_or((
            rgb_bgr(0, 0, 0),
            rgb_bgr(255, 255, 255),
            rgb_bgr(255, 224, 0),
        ));
        return PillVisuals {
            alpha: 255,
            bg_bgr: win_bg,
            fg_bgr: win_fg,
            sub_bgr: win_hl,
            border_bgr: win_hl,
            specular_bgr: None,
            accent_bgr: win_hl,
            border_px: 2,
            solid_high_contrast: true,
        };
    }

    match state.theme {
        OverlayTheme::HighContrast => PillVisuals {
            alpha: 255,
            bg_bgr: rgb_bgr(10, 10, 10),
            fg_bgr: rgb_bgr(255, 255, 255),
            sub_bgr: rgb_bgr(255, 224, 0),
            border_bgr: accent_bgr,
            specular_bgr: None,
            accent_bgr,
            border_px: 2,
            solid_high_contrast: true,
        },
        OverlayTheme::LiquidGlassLight => {
            // Kính mờ sáng bán trong suốt, viền sáng specular 1 px, chữ mực đậm tương phản > 13:1.
            let alpha = if state.high_contrast { 236 } else { 218 };
            PillVisuals {
                alpha,
                bg_bgr: rgb_bgr(242, 246, 254),
                fg_bgr: rgb_bgr(14, 20, 34),
                sub_bgr: rgb_bgr(26, 72, 152),
                border_bgr: rgb_bgr(164, 184, 214),
                specular_bgr: Some(rgb_bgr(255, 255, 255)),
                accent_bgr,
                border_px: 1,
                solid_high_contrast: false,
            }
        }
        OverlayTheme::LiquidGlassDark => {
            // Kính mờ tối bán trong suốt, viền sáng specular 1 px, chữ trắng sáng tương phản > 14:1.
            let alpha = if state.high_contrast { 232 } else { 212 };
            PillVisuals {
                alpha,
                bg_bgr: rgb_bgr(16, 22, 36),
                fg_bgr: rgb_bgr(246, 250, 255),
                sub_bgr: rgb_bgr(186, 214, 255),
                border_bgr: rgb_bgr(112, 138, 178),
                specular_bgr: Some(rgb_bgr(206, 226, 255)),
                accent_bgr,
                border_px: 1,
                solid_high_contrast: false,
            }
        }
    }
}

#[cfg(windows)]
pub use win_status_bar::StatusBarWindow;

#[cfg(windows)]
mod win_status_bar {
    use std::mem::size_of;
    use std::panic::catch_unwind;

    use core_common::MicStatus;
    use tracing::error;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
        DT_LEFT, DT_SINGLELINE, DT_VCENTER, DrawTextW, Ellipse, EndPaint, FONT_CHARSET,
        FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, FW_BOLD, FW_NORMAL, FillRect,
        GetSysColor, HBRUSH, HGDIOBJ, InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, PS_SOLID,
        RoundRect, SRCCOPY, SetBkMode, SetTextColor, TRANSPARENT, UpdateWindow,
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

    use super::{OverlayPosition, StatusBarState, mode_descriptor, resolve_pill_visuals};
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
        last_alpha: u8,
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
                    340,
                    52,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                )
            }
            .map_err(|e| UiError::WindowCreate(e.to_string()))?;

            let init_vis = resolve_pill_visuals(&initial, is_system_high_contrast(), None);
            let inner = Box::new(PillInner {
                state: initial,
                width: 340,
                height: 52,
                dpi: monitor.dpi,
                last_alpha: init_vis.alpha,
            });
            // SAFETY: Lưu state vào `GWLP_USERDATA`; sẽ giải phóng tại `WM_NCDESTROY`.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(inner) as isize);
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    PILL_COLOR_KEY,
                    init_vis.alpha,
                    LWA_COLORKEY | LWA_ALPHA,
                );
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

        /// Vẽ lại Status Bar (dùng khi Windows bật/tắt High Contrast hệ thống).
        pub fn refresh(&mut self) {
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

            // SAFETY: Cập nhật kích thước, độ trong suốt, vị trí góc màn hình và timer trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if ptr.is_null() {
                    return;
                }
                let inner = &mut *ptr;
                inner.dpi = self.monitor.dpi;

                let vis = resolve_pill_visuals(&inner.state, is_system_high_contrast(), None);
                if vis.alpha != inner.last_alpha {
                    let _ = SetLayeredWindowAttributes(
                        hwnd,
                        PILL_COLOR_KEY,
                        vis.alpha,
                        LWA_COLORKEY | LWA_ALPHA,
                    );
                    inner.last_alpha = vis.alpha;
                }

                let s = inner.state.scale.clamp(0.8, 2.5) * dpi_scale;
                let has_sub =
                    !inner.state.partial.is_empty() || !inner.state.last_command.is_empty();
                let w = (348.0 * s).round() as i32;
                let h = (if has_sub { 66.0 } else { 44.0 } * s).round() as i32;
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

        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PillInner;
        if !ptr.is_null() {
            let inner = unsafe { &mut *ptr };
            let w = inner.width.max(1);
            let h = inner.height.max(1);
            let s = inner.state.scale.clamp(0.8, 2.5) * (inner.dpi as f32 / 96.0).max(1.0);

            let sys_hc = is_system_high_contrast();
            let sys_colors = if sys_hc {
                // SAFETY: `GetSysColor` chỉ đọc bảng màu hệ thống Windows hiện hành.
                Some(unsafe {
                    (
                        GetSysColor(COLOR_WINDOW),
                        GetSysColor(COLOR_WINDOWTEXT),
                        GetSysColor(COLOR_HIGHLIGHT),
                    )
                })
            } else {
                None
            };

            let vis = resolve_pill_visuals(&inner.state, sys_hc, sys_colors);
            if vis.alpha != inner.last_alpha {
                // SAFETY: Đồng bộ độ mờ/đặc ngay lập tức khi Windows High Contrast đổi trạng thái.
                unsafe {
                    let _ = SetLayeredWindowAttributes(
                        hwnd,
                        PILL_COLOR_KEY,
                        vis.alpha,
                        LWA_COLORKEY | LWA_ALPHA,
                    );
                }
                inner.last_alpha = vis.alpha;
            }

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

                let is_light = inner.state.theme == super::OverlayTheme::LiquidGlassLight;
                let (icon, label, _) = mode_descriptor(inner.state.mode, is_light);

                // 1. Nền pill bo tròn lớn (Liquid Glass hoặc High Contrast đặc).
                let radius = (22.0 * s).round().min(h as f32) as i32;
                let pen_w = if vis.solid_high_contrast {
                    (2.0 * s).round().max(2.0) as i32
                } else {
                    1
                };
                if let Some(bg_br) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateSolidBrush(COLORREF(vis.bg_bgr)) }.0))
                    && let Some(pen) = OwnedGdiObj::new(HGDIOBJ(
                        unsafe { CreatePen(PS_SOLID, pen_w, COLORREF(vis.border_bgr)) }.0,
                    ))
                {
                    let _sb = SelectObjGuard::select(mem_dc.hdc(), bg_br.raw());
                    let _sp = SelectObjGuard::select(mem_dc.hdc(), pen.raw());
                    unsafe {
                        let _ = RoundRect(mem_dc.hdc(), 0, 0, w, h, radius, radius);
                    }
                }

                // 2. Viền sáng specular 1 px cạnh trên đặc trưng Liquid Glass (tắt khi High Contrast).
                if let Some(spec_bgr) = vis.specular_bgr
                    && let Some(spec_pen) = OwnedGdiObj::new(HGDIOBJ(
                        unsafe { CreatePen(PS_SOLID, 1, COLORREF(spec_bgr)) }.0,
                    ))
                {
                    let _sp = SelectObjGuard::select(mem_dc.hdc(), spec_pen.raw());
                    let inset = (radius / 2).max(10).min(w / 4);
                    unsafe {
                        let _ = MoveToEx(mem_dc.hdc(), inset, 1, None);
                        let _ = LineTo(mem_dc.hdc(), w - inset, 1);
                    }
                }

                // 3. Chấm đèn màu trạng thái đa giác quan bên trái.
                let pad = (14.0 * s).round() as i32;
                let dot_d = (10.0 * s).round().max(8.0) as i32;
                let dot_y = ((36.0 * s).round() as i32 - dot_d) / 2 + (4.0 * s).round() as i32;
                if let Some(dot_br) = OwnedGdiObj::new(HGDIOBJ(
                    unsafe { CreateSolidBrush(COLORREF(vis.accent_bgr)) }.0,
                )) && let Some(dot_pen) = OwnedGdiObj::new(HGDIOBJ(
                    unsafe { CreatePen(PS_SOLID, 1, COLORREF(vis.accent_bgr)) }.0,
                )) {
                    let _sb = SelectObjGuard::select(mem_dc.hdc(), dot_br.raw());
                    let _sp = SelectObjGuard::select(mem_dc.hdc(), dot_pen.raw());
                    unsafe {
                        let _ = Ellipse(mem_dc.hdc(), pad, dot_y, pad + dot_d, dot_y + dot_d);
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
                }

                let text_left = pad + dot_d + (9.0 * s).round() as i32;
                let mut hdr_rect = RECT {
                    left: text_left,
                    top: (6.0 * s).round() as i32,
                    right: w - pad,
                    bottom: (36.0 * s).round() as i32,
                };
                if let Some(ref fm) = font_main {
                    let _sf = SelectObjGuard::select(mem_dc.hdc(), fm.raw());
                    let mut wide: Vec<u16> = header.encode_utf16().collect();
                    unsafe {
                        SetTextColor(mem_dc.hdc(), COLORREF(vis.fg_bgr));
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
                            left: text_left,
                            top: (35.0 * s).round() as i32,
                            right: w - pad,
                            bottom: h - (6.0 * s).round() as i32,
                        };
                        let mut wide: Vec<u16> = sub_text.encode_utf16().collect();
                        unsafe {
                            SetTextColor(mem_dc.hdc(), COLORREF(vis.sub_bgr));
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_overlay_theme_variants() {
        assert_eq!(
            OverlayTheme::from_str_lossy("liquid-glass-dark"),
            OverlayTheme::LiquidGlassDark
        );
        assert_eq!(
            OverlayTheme::from_str_lossy("liquid-glass-light"),
            OverlayTheme::LiquidGlassLight
        );
        assert_eq!(
            OverlayTheme::from_str_lossy("high-contrast"),
            OverlayTheme::HighContrast
        );
        assert_eq!(
            OverlayTheme::from_str_lossy("unknown"),
            OverlayTheme::LiquidGlassDark
        );
    }

    #[test]
    fn system_high_contrast_forces_solid_opaque_pill() {
        let state = StatusBarState {
            theme: OverlayTheme::LiquidGlassLight,
            high_contrast: false,
            follow_system_hc: true,
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, true, Some((0x000000, 0xFFFFFF, 0x00FFFF)));
        assert_eq!(vis.alpha, 255);
        assert!(vis.solid_high_contrast);
        assert!(vis.specular_bgr.is_none());
        assert_eq!(vis.border_px, 2);
    }

    #[test]
    fn liquid_glass_modes_use_translucent_alpha_and_1px_specular() {
        let dark = StatusBarState {
            theme: OverlayTheme::LiquidGlassDark,
            high_contrast: false,
            follow_system_hc: true,
            ..StatusBarState::default()
        };
        let v_dark = resolve_pill_visuals(&dark, false, None);
        assert!(v_dark.alpha < 255 && v_dark.alpha >= 200);
        assert!(v_dark.specular_bgr.is_some());
        assert_eq!(v_dark.border_px, 1);

        let light = StatusBarState {
            theme: OverlayTheme::LiquidGlassLight,
            high_contrast: false,
            follow_system_hc: true,
            ..StatusBarState::default()
        };
        let v_light = resolve_pill_visuals(&light, false, None);
        assert!(v_light.alpha < 255 && v_light.alpha >= 200);
        assert!(v_light.specular_bgr.is_some());
        assert_ne!(v_dark.bg_bgr, v_light.bg_bgr);
    }
}
