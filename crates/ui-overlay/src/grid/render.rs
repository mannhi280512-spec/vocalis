use std::mem::size_of;
use std::panic::catch_unwind;

use core_common::config::GridSettings;
use tracing::error;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, COLOR_HIGHLIGHT, COLOR_HIGHLIGHTTEXT, COLOR_WINDOWTEXT,
    CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateSolidBrush,
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, DrawTextW, EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION,
    FONT_OUTPUT_PRECISION, FONT_QUALITY, FW_BOLD, FillRect, GetSysColor, HBRUSH, HGDIOBJ,
    InvalidateRect, LineTo, MoveToEx, OPAQUE, PAINTSTRUCT, PS_SOLID, Rectangle, SRCCOPY,
    SetBkColor, SetBkMode, SetTextColor, UpdateWindow,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HWND_TOPMOST, LWA_ALPHA,
    LWA_COLORKEY, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT, WNDCLASSEXW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::dpi::{is_system_high_contrast, parse_hex_colorref};
use crate::error::UiError;
use crate::grid::{GridCell, GridModel, RectPx};
use crate::monitors::MonitorInfo;
use crate::raii::{DeleteDcGuard, OwnedGdiObj, OwnedHwnd, SelectObjGuard};

/// Color key trong suốt cho nền lưới (Magenta `#FF00FF`, không trùng màu lưới/nhãn).
const GRID_COLOR_KEY: COLORREF = COLORREF(0x00FF_00FF);

/// Dữ liệu vẽ cho cửa sổ Mouse Grid (thuộc quyền sở hữu của UI thread).
#[derive(Debug, Clone)]
pub struct GridRenderData {
    pub monitor_rect: RectPx,
    pub dpi: u32,
    pub current_rect: RectPx,
    pub cells: Vec<GridCell>,
    pub target_point: (i32, i32),
    pub drag_mark: Option<(i32, i32)>,
    pub line_color: u32,
    pub label_fg: u32,
    pub label_bg: u32,
    pub label_scale: f32,
    pub opacity: f32,
    pub follow_system_hc: bool,
}

impl GridRenderData {
    #[must_use]
    pub fn from_model(
        monitor: MonitorInfo,
        model: &GridModel,
        cfg: &GridSettings,
        follow_system_hc: bool,
    ) -> Self {
        Self {
            monitor_rect: monitor.rect,
            dpi: monitor.dpi,
            current_rect: model.current_rect(),
            cells: model.cells(),
            target_point: model.target_point(),
            drag_mark: model.drag_mark(),
            line_color: parse_hex_colorref(&cfg.line_color, 0x00FF_FFFF),
            label_fg: parse_hex_colorref(&cfg.label_fg, 0x0000_FFFF),
            label_bg: parse_hex_colorref(&cfg.label_bg, 0x0000_0000),
            label_scale: cfg.label_scale.clamp(0.5, 4.0),
            opacity: cfg.opacity.clamp(0.2, 1.0),
            follow_system_hc,
        }
    }
}

struct GridWindowState {
    data: Option<GridRenderData>,
}

/// Cửa sổ Win32 click-through, topmost, không chiếm focus dùng vẽ Mouse Grid.
pub struct GridOverlayWindow {
    hwnd: OwnedHwnd,
    visible: bool,
}

impl GridOverlayWindow {
    pub fn create() -> Result<Self, UiError> {
        let class_name = w!("VocalisMouseGridClass");
        // SAFETY: Lấy HMODULE hiện tại cho việc đăng ký lớp cửa sổ.
        let hinst =
            unsafe { GetModuleHandleW(None) }.map_err(|e| UiError::WindowCreate(e.to_string()))?;

        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(grid_wnd_proc),
            hInstance: hinst.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        // SAFETY: Đăng ký lớp cửa sổ (bỏ qua lỗi nếu đã đăng ký trước đó trong cùng process).
        unsafe {
            let _ = RegisterClassExW(&wc);
        }

        let ex_style =
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;

        // SAFETY: Tạo cửa sổ popup rỗng trên UI thread; `OwnedHwnd` tự `DestroyWindow` khi `Drop`.
        let hwnd = unsafe {
            CreateWindowExW(
                ex_style,
                class_name,
                w!("Vocalis Mouse Grid"),
                WS_POPUP,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(hinst.into()),
                None,
            )
        }
        .map_err(|e| UiError::WindowCreate(e.to_string()))?;

        let state = Box::new(GridWindowState { data: None });
        // SAFETY: Gắn con trỏ state vào `GWLP_USERDATA`; con trỏ sẽ được giải phóng trong `WM_NCDESTROY`.
        unsafe {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
            let _ = SetLayeredWindowAttributes(hwnd, GRID_COLOR_KEY, 220, LWA_COLORKEY | LWA_ALPHA);
        }

        Ok(Self {
            hwnd: OwnedHwnd(hwnd),
            visible: false,
        })
    }

    pub fn show(&mut self, data: GridRenderData) {
        let rect = data.monitor_rect;
        let alpha = (data.opacity * 255.0).round().clamp(40.0, 255.0) as u8;
        let hwnd = self.hwnd.hwnd();

        // SAFETY: Chỉ truy cập `GWLP_USERDATA` trên UI thread sở hữu `hwnd`.
        unsafe {
            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut GridWindowState;
            if !ptr.is_null() {
                (*ptr).data = Some(data);
            }
            let _ =
                SetLayeredWindowAttributes(hwnd, GRID_COLOR_KEY, alpha, LWA_COLORKEY | LWA_ALPHA);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOPMOST),
                rect.left,
                rect.top,
                rect.width().max(1),
                rect.height().max(1),
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            let _ = InvalidateRect(Some(hwnd), None, false);
            let _ = UpdateWindow(hwnd);
        }
        self.visible = true;
    }

    pub fn hide(&mut self) {
        if self.visible {
            // SAFETY: Ẩn cửa sổ trên UI thread mà không thay đổi focus ứng dụng khác.
            unsafe {
                let _ = ShowWindow(self.hwnd.hwnd(), SW_HIDE);
            }
            self.visible = false;
        }
    }

    #[must_use]
    pub const fn is_visible(&self) -> bool {
        self.visible
    }
}

unsafe extern "system" fn grid_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let result = catch_unwind(|| match msg {
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        WM_PAINT => {
            // SAFETY: Đang xử lý `WM_PAINT` trên UI thread sở hữu `hwnd`.
            unsafe { paint_grid(hwnd) };
            LRESULT(0)
        }
        WM_NCDESTROY => {
            // SAFETY: Giải phóng state gắn ở `GWLP_USERDATA` đúng một lần khi cửa sổ bị hủy.
            unsafe {
                let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut GridWindowState;
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr));
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
        // SAFETY: Chuyển các thông điệp còn lại về `DefWindowProcW`.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    });

    match result {
        Ok(res) => res,
        Err(_) => {
            error!("Panic caught inside grid_wnd_proc (prevented UB across FFI)");
            // SAFETY: Fallback an toàn khi bắt panic.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}

/// # Safety
/// Chỉ gọi trong `WM_PAINT` trên UI thread sở hữu `hwnd`.
unsafe fn paint_grid(hwnd: HWND) {
    let mut ps = PAINTSTRUCT::default();
    // SAFETY: Khớp cặp `BeginPaint` / `EndPaint` trên `hwnd`.
    let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
    if hdc.0.is_null() {
        return;
    }

    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const GridWindowState;
    if !ptr.is_null()
        && let Some(data) = unsafe { (*ptr).data.as_ref() }
    {
        let w = data.monitor_rect.width().max(1);
        let h = data.monitor_rect.height().max(1);

        // Double-buffer memory DC + bitmap (toàn bộ bọc RAII để không rò rỉ GDI object).
        if let Some(mem_dc) = DeleteDcGuard::new(unsafe { CreateCompatibleDC(Some(hdc)) })
            && let Some(bmp) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreateCompatibleBitmap(hdc, w, h) }.0))
        {
            let _sel_bmp = SelectObjGuard::select(mem_dc.hdc(), bmp.raw());
            // Tô nền bằng color key trong suốt.
            if let Some(key_brush) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreateSolidBrush(GRID_COLOR_KEY) }.0))
            {
                let full = RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                unsafe {
                    FillRect(mem_dc.hdc(), &full, HBRUSH(key_brush.raw().0));
                }
            }

            // Chọn bảng màu (tuân thủ Windows High Contrast nếu đang bật).
            let (line_col, fg_col, bg_col) = if data.follow_system_hc && is_system_high_contrast() {
                unsafe {
                    (
                        COLORREF(GetSysColor(COLOR_WINDOWTEXT)),
                        COLORREF(GetSysColor(COLOR_HIGHLIGHTTEXT)),
                        COLORREF(GetSysColor(COLOR_HIGHLIGHT)),
                    )
                }
            } else {
                (
                    COLORREF(data.line_color),
                    COLORREF(data.label_fg),
                    COLORREF(data.label_bg),
                )
            };

            let ox = data.monitor_rect.left;
            let oy = data.monitor_rect.top;
            let cur = data.current_rect;
            let dpi_scale = (data.dpi as f32 / 96.0).max(1.0);
            let pen_w = (2.0 * dpi_scale).round().max(1.0) as i32;

            // Vẽ khung ngoài và đường chia ô lưới.
            if let Some(pen) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, pen_w, line_col) }.0))
            {
                let _sel_pen = SelectObjGuard::select(mem_dc.hdc(), pen.raw());
                for cell in &data.cells {
                    let r = cell.rect;
                    let x0 = r.left - ox;
                    let y0 = r.top - oy;
                    let x1 = (r.right - ox).saturating_sub(1);
                    let y1 = (r.bottom - oy).saturating_sub(1);
                    unsafe {
                        let _ = MoveToEx(mem_dc.hdc(), x0, y0, None);
                        let _ = LineTo(mem_dc.hdc(), x1, y0);
                        let _ = LineTo(mem_dc.hdc(), x1, y1);
                        let _ = LineTo(mem_dc.hdc(), x0, y1);
                        let _ = LineTo(mem_dc.hdc(), x0, y0);
                    }
                }
            }

            // Vẽ nhãn số trên ô nền đặc tương phản cao, font tỷ lệ theo DPI & kích thước ô.
            let min_side = cur.width().min(cur.height()).max(18);
            let font_px = (((min_side as f32 * 0.14) * data.label_scale)
                .clamp(14.0 * dpi_scale, 56.0 * dpi_scale)) as i32;
            let font_obj = OwnedGdiObj::new(HGDIOBJ(
                unsafe {
                    CreateFontW(
                        -font_px,
                        0,
                        0,
                        0,
                        FW_BOLD.0 as i32,
                        0,
                        0,
                        0,
                        FONT_CHARSET(1), // DEFAULT_CHARSET
                        FONT_OUTPUT_PRECISION(0),
                        FONT_CLIP_PRECISION(0),
                        FONT_QUALITY(5), // CLEARTYPE_QUALITY
                        0,
                        w!("Segoe UI"),
                    )
                }
                .0,
            ));
            let _sel_font = font_obj
                .as_ref()
                .map(|f| SelectObjGuard::select(mem_dc.hdc(), f.raw()));

            if let Some(badge_brush) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreateSolidBrush(bg_col) }.0))
                && let Some(border_pen) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, 1, line_col) }.0))
            {
                let _sel_br = SelectObjGuard::select(mem_dc.hdc(), badge_brush.raw());
                let _sel_pen = SelectObjGuard::select(mem_dc.hdc(), border_pen.raw());
                unsafe {
                    SetTextColor(mem_dc.hdc(), fg_col);
                    SetBkColor(mem_dc.hdc(), bg_col);
                    SetBkMode(mem_dc.hdc(), OPAQUE);
                }

                for cell in &data.cells {
                    let (cx, cy) = cell.rect.center();
                    let lx = cx - ox;
                    let ly = cy - oy;
                    let badge_w = ((font_px as f32 * 1.45) as i32)
                        .min((cell.rect.width() - 4).max(16))
                        .max(16);
                    let badge_h = ((font_px as f32 * 1.25) as i32)
                        .min((cell.rect.height() - 4).max(14))
                        .max(14);
                    let mut badge = RECT {
                        left: lx - badge_w / 2,
                        top: ly - badge_h / 2,
                        right: lx + badge_w / 2,
                        bottom: ly + badge_h / 2,
                    };
                    let mut label_w: Vec<u16> = cell.label.to_string().encode_utf16().collect();
                    unsafe {
                        let _ = Rectangle(
                            mem_dc.hdc(),
                            badge.left,
                            badge.top,
                            badge.right,
                            badge.bottom,
                        );
                        DrawTextW(
                            mem_dc.hdc(),
                            &mut label_w,
                            &mut badge,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                }
            }

            // Vẽ tâm con trỏ mục tiêu (chữ thập đỏ/vàng nổi bật) + điểm mark kéo thả nếu có.
            let tx = data.target_point.0 - ox;
            let ty = data.target_point.1 - oy;
            if let Some(cross_pen) = OwnedGdiObj::new(HGDIOBJ(
                unsafe { CreatePen(PS_SOLID, 2, COLORREF(0x0000_40FF)) }.0,
            )) {
                let _sel_cross = SelectObjGuard::select(mem_dc.hdc(), cross_pen.raw());
                let r = (8.0 * dpi_scale) as i32;
                unsafe {
                    let _ = MoveToEx(mem_dc.hdc(), tx - r, ty, None);
                    let _ = LineTo(mem_dc.hdc(), tx + r + 1, ty);
                    let _ = MoveToEx(mem_dc.hdc(), tx, ty - r, None);
                    let _ = LineTo(mem_dc.hdc(), tx, ty + r + 1);
                }
            }

            if let Some((mx, my)) = data.drag_mark
                && let Some(mark_brush) = OwnedGdiObj::new(HGDIOBJ(
                    unsafe { CreateSolidBrush(COLORREF(0x0000_FF00)) }.0,
                ))
            {
                let rx = mx - ox;
                let ry = my - oy;
                let r = (6.0 * dpi_scale) as i32;
                let mr = RECT {
                    left: rx - r,
                    top: ry - r,
                    right: rx + r,
                    bottom: ry + r,
                };
                unsafe {
                    FillRect(mem_dc.hdc(), &mr, HBRUSH(mark_brush.raw().0));
                }
            }

            // Blit toàn bộ khung hình đã vẽ sang cửa sổ.
            unsafe {
                let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc.hdc()), 0, 0, SRCCOPY);
            }
        }
    }

    // SAFETY: Kết thúc `WM_PAINT` khớp với `BeginPaint`.
    unsafe {
        let _ = EndPaint(hwnd, &ps);
    }
}
