//! Lớp hiệu ứng trực quan & gợi ý trước đường đi của Agent (**Agent Trajectory & FX Overlay**).
//!
//! Vẽ bằng Win32 GDI thuần (`WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE`),
//! hoàn toàn click-through, không cướp focus, hỗ trợ đa màn hình khác DPI & tọa độ âm,
//! chạy 60 fps chỉ khi có hiệu ứng và tự ẩn (tắt timer, 0% CPU) ngay khi kết thúc.
//!
//! Bốn lớp hiệu ứng nổi bật đồng bộ với Dynamic Island:
//! 1. **Đường dẫn động (Trajectory Path):** đường cong mượt phát sáng kèm mũi tên chuyển động,
//!    đầu sao chổi dẫn đường và đánh số bước `1 → 2 → 3` cho kéo thả / Macro chuỗi.
//! 2. **Vòng ngắm mục tiêu & Sóng lan tỏa (Target Reticle + Click Ripple):** vòng ngắm hội tụ vào
//!    điểm đích trước khi bấm và vòng sóng lan tỏa khi click, kéo thả hoặc cuộn trang.
//! 3. **Hào quang Agent (Agent Active Aura):** viền phát sáng dải màu Siri quanh mép màn hình
//!    đang thao tác mỗi khi Agent gợi ý hoặc thực thi hành động.
//! 4. **Nhãn hành động nổi (Action Badge):** hộp pill nhỏ gọn cạnh điểm đích ghi rõ lệnh sắp chạy
//!    kèm thanh tiến trình đếm ngược trước khi thực thi.

use crate::grid::RectPx;
use crate::status_bar::OverlayTheme;

/// Loại thao tác của từng bước để phân biệt màu sắc, biểu tượng và hiệu ứng trực quan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentStepKind {
    Move,
    Click,
    DoubleClick,
    RightClick,
    Drag,
    Scroll { dx: i32, dy: i32 },
    KeyOrMacro,
    Launch,
}

impl AgentStepKind {
    /// Biểu tượng ngắn gọn hiển thị trên nhãn hành động nổi (không chỉ dựa vào màu sắc).
    #[must_use]
    pub const fn badge_icon(self) -> &'static str {
        match self {
            Self::Move => "➤",
            Self::Click => "◎",
            Self::DoubleClick => "◉",
            Self::RightClick => "◈",
            Self::Drag => "⇄",
            Self::Scroll { dy, dx } => {
                if dy > 0 {
                    "▲"
                } else if dy < 0 {
                    "▼"
                } else if dx < 0 {
                    "◀"
                } else {
                    "▶"
                }
            }
            Self::KeyOrMacro => "⌨",
            Self::Launch => "⚡",
        }
    }

    /// Màu chủ đạo RGB (chưa đảo BGR) cho từng loại hành động ở chế độ chuẩn.
    #[must_use]
    pub const fn accent_rgb(self) -> (u8, u8, u8) {
        match self {
            Self::Move => (0, 224, 255),           // Cyan sáng
            Self::Click => (48, 220, 255),         // Cyan điện
            Self::DoubleClick => (184, 96, 255),   // Tím Siri nổi bật
            Self::RightClick => (255, 192, 56),    // Vàng hổ phách
            Self::Drag => (255, 104, 192),         // Hồng tím năng lượng
            Self::Scroll { .. } => (84, 178, 255), // Xanh da trời
            Self::KeyOrMacro => (74, 236, 168),    // Ngọc lục bảo
            Self::Launch => (96, 148, 255),        // Xanh điện
        }
    }
}

/// Một điểm dừng / đích trong lộ trình thực thi của Agent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentWaypoint {
    pub x: i32,
    pub y: i32,
    pub kind: AgentStepKind,
    pub label: String,
}

/// Kế hoạch gợi ý đường đi của Agent hiển thị trước khi thực thi.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentPlanPreview {
    /// Tọa độ con trỏ xuất phát (pixel vật lý màn hình ảo).
    pub origin: (i32, i32),
    /// Danh sách các bước đi (1 bước cho click/di chuyển đơn; nhiều bước cho kéo thả / macro chuỗi).
    pub waypoints: Vec<AgentWaypoint>,
    /// Tiêu đề tóm tắt hiển thị trên nhãn nổi & Dynamic Island.
    pub action_title: String,
    /// Thời lượng pha xem trước (ms) trước khi hành động được thực thi tự động.
    pub preview_ms: u32,
}

/// Sự kiện tác động khi Agent thực thi xong tại một điểm (kích hoạt sóng lan tỏa & hào quang).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentImpactEvent {
    pub x: i32,
    pub y: i32,
    pub kind: AgentStepKind,
    pub label: String,
}

/// Tùy chọn phong cách & bật/tắt từng lớp hiệu ứng của Agent (đồng bộ từ `settings.toml`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AgentEffectStyle {
    pub enabled: bool,
    pub screen_aura: bool,
    pub path_preview: bool,
    pub action_badge: bool,
    pub theme: OverlayTheme,
    pub high_contrast: bool,
    pub follow_system_hc: bool,
    pub scale: f32,
}

impl Default for AgentEffectStyle {
    fn default() -> Self {
        Self {
            enabled: true,
            screen_aura: true,
            path_preview: true,
            action_badge: true,
            theme: OverlayTheme::LiquidGlassDark,
            high_contrast: true,
            follow_system_hc: true,
            scale: 1.25,
        }
    }
}

/// Chuyển RGB sang `COLORREF` (`0x00BBGGRR`) và tránh trùng color-key Magenta (`#FF00FF`).
#[must_use]
const fn safe_rgb_bgr(r: u8, g: u8, b: u8) -> u32 {
    let safe_g = if r == 255 && g == 0 && b == 255 { 1 } else { g };
    (r as u32) | ((safe_g as u32) << 8) | ((b as u32) << 16)
}

#[must_use]
fn blend_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let k = t.clamp(0.0, 1.0);
    let r = a.0 as f32 + (b.0 as f32 - a.0 as f32) * k;
    let g = a.1 as f32 + (b.1 as f32 - a.1 as f32) * k;
    let bl = a.2 as f32 + (b.2 as f32 - a.2 as f32) * k;
    (r.round() as u8, g.round() as u8, bl.round() as u8)
}

/// Dải màu tuần hoàn phong cách Siri / AI Agent (đồng bộ với Dynamic Island).
#[must_use]
fn siri_gradient_rgb(t: f32) -> (u8, u8, u8) {
    let u = t.rem_euclid(1.0);
    const C0: (u8, u8, u8) = (0, 228, 255); // Cyan
    const C1: (u8, u8, u8) = (84, 134, 255); // Electric Blue
    const C2: (u8, u8, u8) = (178, 92, 255); // Violet
    const C3: (u8, u8, u8) = (255, 102, 190); // Rose Pink
    if u < 0.25 {
        blend_rgb(C0, C1, u / 0.25)
    } else if u < 0.50 {
        blend_rgb(C1, C2, (u - 0.25) / 0.25)
    } else if u < 0.75 {
        blend_rgb(C2, C3, (u - 0.50) / 0.25)
    } else {
        blend_rgb(C3, C0, (u - 0.75) / 0.25)
    }
}

#[must_use]
fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Tính điểm điều khiển của đường cong Bezier bậc 2 nối `p0 -> p1`.
/// Với đoạn rất ngắn (`< 28 px`) giữ gần như thẳng; với đoạn dài tạo cung uốn nhẹ tự nhiên.
#[must_use]
pub fn compute_curve_control(p0: (i32, i32), p1: (i32, i32)) -> (f32, f32) {
    let dx = (p1.0 - p0.0) as f32;
    let dy = (p1.1 - p0.1) as f32;
    let dist = (dx * dx + dy * dy).sqrt();
    let mx = (p0.0 + p1.0) as f32 * 0.5;
    let my = (p0.1 + p1.1) as f32 * 0.5;
    if dist < 28.0 {
        return (mx, my);
    }
    // Pháp tuyến hướng hơi cong lên trên (hoặc sang trái nếu đi dọc) để tự nhiên với mắt nhìn.
    let mut nx = -dy / dist;
    let mut ny = dx / dist;
    if ny > 0.25 {
        nx = -nx;
        ny = -ny;
    }
    let bend = (dist * 0.14).clamp(10.0, 56.0);
    (mx + nx * bend, my + ny * bend)
}

/// Nội suy một điểm trên đường cong Bezier bậc 2 theo tham số `t ∈ [0.0, 1.0]`.
#[must_use]
pub fn quadratic_bezier_point(
    p0: (f32, f32),
    ctrl: (f32, f32),
    p1: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let u = 1.0 - t.clamp(0.0, 1.0);
    let tt = t.clamp(0.0, 1.0);
    let x = u * u * p0.0 + 2.0 * u * tt * ctrl.0 + tt * tt * p1.0;
    let y = u * u * p0.1 + 2.0 * u * tt * ctrl.1 + tt * tt * p1.1;
    (x, y)
}

/// Vector tiếp tuyến (chưa chuẩn hóa) của đường cong Bezier bậc 2 tại `t`.
#[must_use]
pub fn quadratic_bezier_tangent(
    p0: (f32, f32),
    ctrl: (f32, f32),
    p1: (f32, f32),
    t: f32,
) -> (f32, f32) {
    let tt = t.clamp(0.0, 1.0);
    let u = 1.0 - tt;
    let tx = 2.0 * u * (ctrl.0 - p0.0) + 2.0 * tt * (p1.0 - ctrl.0);
    let ty = 2.0 * u * (ctrl.1 - p0.1) + 2.0 * tt * (p1.1 - ctrl.1);
    (tx, ty)
}

/// Lấy mẫu chuỗi tọa độ chuột mượt dọc đúng đường cong gợi ý `p0 -> p1` (dùng cho Agent glide).
#[must_use]
pub fn sample_smooth_path(p0: (i32, i32), p1: (i32, i32), steps: usize) -> Vec<(i32, i32)> {
    let count = steps.clamp(1, 24);
    let dx = p1.0 - p0.0;
    let dy = p1.1 - p0.1;
    if dx.abs() <= 4 && dy.abs() <= 4 {
        return vec![p1];
    }
    let ctrl = compute_curve_control(p0, p1);
    let start = (p0.0 as f32, p0.1 as f32);
    let end = (p1.0 as f32, p1.1 as f32);
    let mut out = Vec::with_capacity(count);
    for i in 1..=count {
        let raw_t = i as f32 / count as f32;
        let eased = ease_out_cubic(raw_t);
        let (x, y) = quadratic_bezier_point(start, ctrl, end, eased);
        let pt = if i == count {
            p1
        } else {
            (x.round() as i32, y.round() as i32)
        };
        if out.last().copied() != Some(pt) {
            out.push(pt);
        }
    }
    out
}

/// Tính vị trí khung nhãn hành động nổi cạnh `(target_x, target_y)`, tự động lật hướng
/// để không bao giờ bị cắt khỏi mép màn hình `bounds`.
#[must_use]
pub fn compute_badge_rect(
    target_x: i32,
    target_y: i32,
    badge_w: i32,
    badge_h: i32,
    bounds: RectPx,
    dpi_scale: f32,
) -> RectPx {
    let margin = (14.0 * dpi_scale.max(1.0)).round() as i32;
    let offset_x = (24.0 * dpi_scale.max(1.0)).round() as i32;
    let offset_y = (26.0 * dpi_scale.max(1.0)).round() as i32;

    let mut left = target_x + offset_x;
    if left + badge_w > bounds.right - margin {
        left = target_x - offset_x - badge_w;
    }
    let min_left = bounds.left + margin;
    let max_left = (bounds.right - margin - badge_w).max(min_left);
    left = left.clamp(min_left, max_left);

    let mut top = target_y - offset_y - badge_h;
    if top < bounds.top + margin {
        top = target_y + offset_y;
    }
    let min_top = bounds.top + margin;
    let max_top = (bounds.bottom - margin - badge_h).max(min_top);
    top = top.clamp(min_top, max_top);

    RectPx::new(left, top, left + badge_w, top + badge_h)
}

#[derive(Debug, Clone)]
struct ActivePlan {
    plan: AgentPlanPreview,
    elapsed_ms: f32,
    /// Đuôi mờ dần sau khi pha xem trước kết thúc (ms).
    tail_ms: f32,
}

impl ActivePlan {
    fn preview_progress(&self) -> f32 {
        let dur = (self.plan.preview_ms as f32).max(120.0);
        (self.elapsed_ms / dur).clamp(0.0, 1.0)
    }

    fn opacity_factor(&self) -> f32 {
        let dur = (self.plan.preview_ms as f32).max(120.0);
        if self.elapsed_ms <= dur {
            // Hiện nhanh trong 60 ms đầu
            (self.elapsed_ms / 60.0).clamp(0.25, 1.0)
        } else {
            let over = self.elapsed_ms - dur;
            (1.0 - over / self.tail_ms.max(1.0)).clamp(0.0, 1.0)
        }
    }

    fn is_done(&self) -> bool {
        let dur = (self.plan.preview_ms as f32).max(120.0);
        self.elapsed_ms >= dur + self.tail_ms
    }
}

#[derive(Debug, Clone)]
struct ActiveRipple {
    x: i32,
    y: i32,
    kind: AgentStepKind,
    elapsed_ms: f32,
    duration_ms: f32,
}

impl ActiveRipple {
    fn progress(&self) -> f32 {
        (self.elapsed_ms / self.duration_ms.max(1.0)).clamp(0.0, 1.0)
    }

    fn is_done(&self) -> bool {
        self.elapsed_ms >= self.duration_ms
    }
}

/// Bộ điều khiển trạng thái animation thuần cho toàn bộ hiệu ứng Agent (test được mọi OS).
#[derive(Debug, Default)]
pub struct AgentFxAnimState {
    active_plan: Option<ActivePlan>,
    ripples: Vec<ActiveRipple>,
    aura_intensity: f32,
    aura_hold_ms: f32,
    phase: f32,
}

impl AgentFxAnimState {
    pub fn start_plan(&mut self, plan: AgentPlanPreview) {
        let preview_ms = plan.preview_ms.clamp(120, 2000);
        let hold = preview_ms as f32 + 420.0;
        self.active_plan = Some(ActivePlan {
            plan,
            elapsed_ms: 0.0,
            tail_ms: 340.0,
        });
        self.aura_intensity = self.aura_intensity.max(0.45);
        self.aura_hold_ms = self.aura_hold_ms.max(hold);
    }

    pub fn trigger_impact(&mut self, impact: AgentImpactEvent) {
        let dur = match impact.kind {
            AgentStepKind::DoubleClick | AgentStepKind::Drag => 640.0,
            AgentStepKind::Click | AgentStepKind::RightClick => 540.0,
            _ => 480.0,
        };
        if self.ripples.len() >= 8 {
            self.ripples.remove(0);
        }
        self.ripples.push(ActiveRipple {
            x: impact.x,
            y: impact.y,
            kind: impact.kind,
            elapsed_ms: 0.0,
            duration_ms: dur,
        });
        self.aura_intensity = self.aura_intensity.max(0.65);
        self.aura_hold_ms = self.aura_hold_ms.max(460.0);
    }

    pub fn clear(&mut self) {
        self.active_plan = None;
        self.ripples.clear();
        self.aura_intensity = 0.0;
        self.aura_hold_ms = 0.0;
    }

    #[must_use]
    pub fn is_active(&self) -> bool {
        self.active_plan.is_some() || !self.ripples.is_empty() || self.aura_intensity > 0.015
    }

    #[must_use]
    pub fn aura_intensity(&self) -> f32 {
        self.aura_intensity
    }

    /// Tiến một bước `dt_secs`. Trả về `true` nếu vẫn còn hiệu ứng cần tiếp tục vẽ.
    pub fn step(&mut self, dt_secs: f32) -> bool {
        let dt = dt_secs.clamp(0.004, 0.1);
        let dt_ms = dt * 1000.0;

        if let Some(plan) = &mut self.active_plan {
            plan.elapsed_ms += dt_ms;
            if plan.is_done() {
                self.active_plan = None;
            }
        }

        for r in &mut self.ripples {
            r.elapsed_ms += dt_ms;
        }
        self.ripples.retain(|r| !r.is_done());

        if self.aura_hold_ms > 0.0 {
            self.aura_hold_ms = (self.aura_hold_ms - dt_ms).max(0.0);
        }

        let target_aura =
            if self.active_plan.is_some() || !self.ripples.is_empty() || self.aura_hold_ms > 0.0 {
                1.0
            } else {
                0.0
            };
        let tau = if target_aura > self.aura_intensity {
            0.055
        } else {
            0.16
        };
        let k = 1.0 - (-dt / tau).exp();
        self.aura_intensity += (target_aura - self.aura_intensity) * k;
        if target_aura == 0.0 && self.aura_intensity < 0.015 {
            self.aura_intensity = 0.0;
        }

        if self.is_active() {
            self.phase = (self.phase + dt * 2.8) % 1000.0;
            true
        } else {
            false
        }
    }

    /// Thu thập toàn bộ điểm tọa độ hiện hữu để chọn vùng bao phủ đa màn hình.
    #[must_use]
    pub fn collect_points(&self) -> Vec<(i32, i32)> {
        let mut pts = Vec::new();
        if let Some(ap) = &self.active_plan {
            pts.push(ap.plan.origin);
            for wp in &ap.plan.waypoints {
                pts.push((wp.x, wp.y));
            }
        }
        for r in &self.ripples {
            pts.push((r.x, r.y));
        }
        pts
    }
}

#[cfg(windows)]
pub use win_agent_fx::AgentFxWindow;

#[cfg(windows)]
mod win_agent_fx {
    use std::mem::size_of;
    use std::panic::catch_unwind;
    use std::time::Instant;

    use tracing::error;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, DC_BRUSH, DC_PEN,
        DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, DrawTextW, Ellipse,
        EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION, FONT_QUALITY, FW_BOLD,
        FillRect, GetStockObject, GetSysColor, HBRUSH, HGDIOBJ, InvalidateRect, LineTo, MoveToEx,
        NULL_BRUSH, PAINTSTRUCT, PS_SOLID, Polygon, RoundRect, SRCCOPY, SetBkMode, SetDCBrushColor,
        SetDCPenColor, SetTextColor, TRANSPARENT, UpdateWindow,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, GWLP_USERDATA, GetWindowLongPtrW, HWND_TOPMOST, KillTimer,
        LWA_ALPHA, LWA_COLORKEY, MA_NOACTIVATE, RegisterClassExW, SW_HIDE, SW_SHOWNOACTIVATE,
        SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW,
        SetWindowPos, ShowWindow, WM_ERASEBKGND, WM_MOUSEACTIVATE, WM_NCDESTROY, WM_PAINT,
        WM_TIMER, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
        WS_EX_TRANSPARENT, WS_POPUP,
    };
    use windows::core::w;

    use super::{
        AgentEffectStyle, AgentFxAnimState, AgentImpactEvent, AgentPlanPreview, AgentStepKind,
        blend_rgb, compute_badge_rect, compute_curve_control, ease_out_cubic,
        quadratic_bezier_point, quadratic_bezier_tangent, safe_rgb_bgr, siri_gradient_rgb,
    };
    use crate::dpi::is_system_high_contrast;
    use crate::error::UiError;
    use crate::grid::RectPx;
    use crate::monitors::{MonitorInfo, enum_monitors, union_monitor_rect};
    use crate::raii::{DeleteDcGuard, OwnedGdiObj, OwnedHwnd, SelectObjGuard};
    use crate::status_bar::OverlayTheme;

    const FX_COLOR_KEY: COLORREF = COLORREF(0x00FF_00FF);
    const TIMER_FX_ANIM: usize = 201;
    const FX_ANIM_MS: u32 = 16; // ~60 fps khi hiệu ứng đang chạy

    struct FxInner {
        style: AgentEffectStyle,
        anim: AgentFxAnimState,
        canvas_rect: RectPx,
        aura_monitor: MonitorInfo,
        visible: bool,
        timer_running: bool,
        last_tick: Instant,
        last_alpha: u8,
        last_rect: RectPx,
    }

    /// Cửa sổ Win32 click-through, topmost, không cướp focus dùng vẽ đường đi & hiệu ứng Agent.
    pub struct AgentFxWindow {
        hwnd: OwnedHwnd,
    }

    impl AgentFxWindow {
        pub fn create(style: AgentEffectStyle) -> Result<Self, UiError> {
            let class_name = w!("VocalisAgentFxClass");
            // SAFETY: Lấy HMODULE tiến trình hiện tại.
            let hinst = unsafe { GetModuleHandleW(None) }
                .map_err(|e| UiError::WindowCreate(e.to_string()))?;

            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(fx_wnd_proc),
                hInstance: hinst.into(),
                lpszClassName: class_name,
                ..Default::default()
            };
            // SAFETY: Đăng ký lớp cửa sổ overlay hiệu ứng Agent.
            unsafe {
                let _ = RegisterClassExW(&wc);
            }

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            // SAFETY: Tạo cửa sổ popup rỗng ban đầu (ẩn) trên UI thread.
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("Vocalis Agent FX Overlay"),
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

            let monitors = enum_monitors();
            let (canvas_rect, aura_monitor) = union_monitor_rect(&monitors, &[]);
            let inner = Box::new(FxInner {
                style,
                anim: AgentFxAnimState::default(),
                canvas_rect,
                aura_monitor,
                visible: false,
                timer_running: false,
                last_tick: Instant::now(),
                last_alpha: 242,
                last_rect: RectPx::new(0, 0, 1, 1),
            });
            // SAFETY: Gắn `FxInner` vào `GWLP_USERDATA`; giải phóng tại `WM_NCDESTROY`.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(inner) as isize);
                let _ =
                    SetLayeredWindowAttributes(hwnd, FX_COLOR_KEY, 242, LWA_COLORKEY | LWA_ALPHA);
            }

            Ok(Self {
                hwnd: OwnedHwnd(hwnd),
            })
        }

        pub fn update_style(&mut self, style: AgentEffectStyle) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Chỉ truy cập `GWLP_USERDATA` trên UI thread sở hữu `hwnd`.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FxInner;
                if !ptr.is_null() {
                    let inner = &mut *ptr;
                    inner.style = style;
                    if !style.enabled {
                        inner.anim.clear();
                        hide_and_stop(hwnd, inner);
                    } else if inner.visible {
                        let _ = InvalidateRect(Some(hwnd), None, false);
                        let _ = UpdateWindow(hwnd);
                    }
                }
            }
        }

        pub fn refresh(&mut self) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Vẽ lại khi Windows bật/tắt High Contrast hệ thống.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FxInner;
                if !ptr.is_null() && (*ptr).visible {
                    let _ = InvalidateRect(Some(hwnd), None, false);
                    let _ = UpdateWindow(hwnd);
                }
            }
        }

        pub fn preview_plan(&mut self, plan: AgentPlanPreview) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Cập nhật kế hoạch gợi ý đường đi & bắt đầu animation trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FxInner;
                if ptr.is_null() {
                    return;
                }
                let inner = &mut *ptr;
                if !inner.style.enabled {
                    return;
                }
                inner.anim.start_plan(plan);
                sync_canvas_and_show(hwnd, inner);
            }
        }

        pub fn trigger_impact(&mut self, impact: AgentImpactEvent) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Kích hoạt hiệu ứng sóng lan tỏa & hào quang trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FxInner;
                if ptr.is_null() {
                    return;
                }
                let inner = &mut *ptr;
                if !inner.style.enabled {
                    return;
                }
                inner.anim.trigger_impact(impact);
                sync_canvas_and_show(hwnd, inner);
            }
        }

        pub fn clear(&mut self) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Xóa toàn bộ hiệu ứng & tắt timer ngay lập tức trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FxInner;
                if !ptr.is_null() {
                    let inner = &mut *ptr;
                    inner.anim.clear();
                    hide_and_stop(hwnd, inner);
                }
            }
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn hide_and_stop(hwnd: HWND, inner: &mut FxInner) {
        if inner.timer_running {
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_FX_ANIM) };
            inner.timer_running = false;
        }
        if inner.visible {
            let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
            inner.visible = false;
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn sync_canvas_and_show(hwnd: HWND, inner: &mut FxInner) {
        let monitors = enum_monitors();
        let pts = inner.anim.collect_points();
        let (canvas_rect, aura_mon) = union_monitor_rect(&monitors, &pts);
        inner.canvas_rect = canvas_rect;
        inner.aura_monitor = aura_mon;
        inner.last_tick = Instant::now();

        let sys_hc = is_system_high_contrast();
        let solid_hc = (inner.style.follow_system_hc && sys_hc)
            || inner.style.theme == OverlayTheme::HighContrast;
        let alpha = if solid_hc { 255_u8 } else { 240_u8 };

        if alpha != inner.last_alpha || !inner.visible {
            let _ = unsafe {
                SetLayeredWindowAttributes(hwnd, FX_COLOR_KEY, alpha, LWA_COLORKEY | LWA_ALPHA)
            };
            inner.last_alpha = alpha;
        }

        if canvas_rect != inner.last_rect || !inner.visible {
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    canvas_rect.left,
                    canvas_rect.top,
                    canvas_rect.width().max(1),
                    canvas_rect.height().max(1),
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
            inner.visible = true;
            inner.last_rect = canvas_rect;
        }

        if !inner.timer_running {
            let _ = unsafe { SetTimer(Some(hwnd), TIMER_FX_ANIM, FX_ANIM_MS, None) };
            inner.timer_running = true;
        }

        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        let _ = unsafe { UpdateWindow(hwnd) };
    }

    unsafe extern "system" fn fx_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let result = catch_unwind(|| match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_TIMER => {
                if wparam.0 == TIMER_FX_ANIM {
                    // SAFETY: Tick animation trên UI thread sở hữu `hwnd`.
                    unsafe { handle_fx_timer(hwnd) };
                }
                LRESULT(0)
            }
            WM_PAINT => {
                // SAFETY: Vẽ lớp hiệu ứng Agent trong `WM_PAINT` trên UI thread.
                unsafe { paint_fx(hwnd) };
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: Dọn timer & giải phóng `FxInner` đúng một lần khi cửa sổ bị hủy.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_FX_ANIM);
                    let ptr = SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0) as *mut FxInner;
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
                error!("Panic caught inside fx_wnd_proc");
                // SAFETY: Fallback an toàn.
                unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
            }
        }
    }

    /// # Safety
    /// Chỉ gọi trong `WM_TIMER` trên UI thread sở hữu `hwnd`.
    unsafe fn handle_fx_timer(hwnd: HWND) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut FxInner;
        if ptr.is_null() {
            return;
        }
        let inner = unsafe { &mut *ptr };
        let now = Instant::now();
        let dt = now.duration_since(inner.last_tick).as_secs_f32();
        inner.last_tick = now;

        let active = inner.anim.step(dt);
        if !active {
            unsafe { hide_and_stop(hwnd, inner) };
            return;
        }

        let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
        let _ = unsafe { UpdateWindow(hwnd) };
    }

    /// # Safety
    /// Chỉ gọi trong `WM_PAINT` trên UI thread sở hữu `hwnd`.
    unsafe fn paint_fx(hwnd: HWND) {
        let mut ps = PAINTSTRUCT::default();
        // SAFETY: Cặp `BeginPaint` / `EndPaint` trên `hwnd`.
        let hdc = unsafe { BeginPaint(hwnd, &mut ps) };
        if hdc.0.is_null() {
            return;
        }

        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const FxInner;
        if !ptr.is_null() {
            let inner = unsafe { &*ptr };
            let w = inner.canvas_rect.width().max(1);
            let h = inner.canvas_rect.height().max(1);

            if let Some(mem_dc) = DeleteDcGuard::new(unsafe { CreateCompatibleDC(Some(hdc)) })
                && let Some(bmp) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateCompatibleBitmap(hdc, w, h) }.0))
            {
                let _sel_bmp = SelectObjGuard::select(mem_dc.hdc(), bmp.raw());
                let dc_brush = unsafe { GetStockObject(DC_BRUSH) };
                let dc_pen = unsafe { GetStockObject(DC_PEN) };
                let null_brush = unsafe { GetStockObject(NULL_BRUSH) };
                let _sel_br = SelectObjGuard::select(mem_dc.hdc(), dc_brush);
                let _sel_pen = SelectObjGuard::select(mem_dc.hdc(), dc_pen);

                // 0. Phủ nền bằng color key trong suốt.
                let full = RECT {
                    left: 0,
                    top: 0,
                    right: w,
                    bottom: h,
                };
                unsafe {
                    SetDCBrushColor(mem_dc.hdc(), FX_COLOR_KEY);
                    FillRect(mem_dc.hdc(), &full, HBRUSH(dc_brush.0));
                }

                let ox = inner.canvas_rect.left;
                let oy = inner.canvas_rect.top;
                let dpi_scale = (inner.aura_monitor.dpi as f32 / 96.0).max(1.0);
                let sys_hc = is_system_high_contrast();
                let solid_hc = (inner.style.follow_system_hc && sys_hc)
                    || inner.style.theme == OverlayTheme::HighContrast;
                let is_light = inner.style.theme == OverlayTheme::LiquidGlassLight && !solid_hc;

                let hc_accent = if inner.style.follow_system_hc && sys_hc {
                    unsafe { GetSysColor(COLOR_HIGHLIGHT) }
                } else {
                    safe_rgb_bgr(255, 224, 0)
                };
                let hc_bg = if inner.style.follow_system_hc && sys_hc {
                    unsafe { GetSysColor(COLOR_WINDOW) }
                } else {
                    safe_rgb_bgr(10, 10, 10)
                };
                let hc_fg = if inner.style.follow_system_hc && sys_hc {
                    unsafe { GetSysColor(COLOR_WINDOWTEXT) }
                } else {
                    safe_rgb_bgr(255, 255, 255)
                };

                // 1. Hào quang viền màn hình (Agent Active Aura).
                if inner.style.screen_aura && inner.anim.aura_intensity > 0.02 {
                    unsafe {
                        draw_screen_aura(
                            mem_dc.hdc(),
                            dc_brush,
                            inner.aura_monitor.rect,
                            ox,
                            oy,
                            dpi_scale,
                            inner.anim.aura_intensity,
                            inner.anim.phase,
                            solid_hc,
                            hc_accent,
                        );
                    }
                }

                // 2. Đường dẫn gợi ý động + vòng ngắm mục tiêu + nhãn hành động nổi.
                if let Some(active_plan) = &inner.anim.active_plan {
                    let fade = active_plan.opacity_factor();
                    let progress = active_plan.preview_progress();
                    let plan = &active_plan.plan;

                    if inner.style.path_preview && fade > 0.02 {
                        unsafe {
                            draw_trajectory_and_reticles(
                                mem_dc.hdc(),
                                dc_brush,
                                null_brush,
                                plan,
                                ox,
                                oy,
                                dpi_scale,
                                progress,
                                fade,
                                inner.anim.phase,
                                solid_hc,
                                is_light,
                                hc_accent,
                                hc_bg,
                                hc_fg,
                            );
                        }
                    }

                    if inner.style.action_badge && fade > 0.05 && !plan.action_title.is_empty() {
                        let (tx, ty, kind) = plan
                            .waypoints
                            .last()
                            .map(|wp| (wp.x, wp.y, wp.kind))
                            .unwrap_or((plan.origin.0, plan.origin.1, AgentStepKind::KeyOrMacro));
                        unsafe {
                            draw_action_badge(
                                mem_dc.hdc(),
                                dc_brush,
                                tx,
                                ty,
                                kind,
                                &plan.action_title,
                                progress,
                                inner.aura_monitor.work_rect,
                                ox,
                                oy,
                                dpi_scale * inner.style.scale.clamp(0.85, 1.8),
                                solid_hc,
                                is_light,
                                hc_accent,
                                hc_bg,
                                hc_fg,
                            );
                        }
                    }
                }

                // 3. Sóng lan tỏa (Click / Drop / Scroll Impact Ripples).
                if inner.style.path_preview {
                    for ripple in &inner.anim.ripples {
                        unsafe {
                            draw_impact_ripple(
                                mem_dc.hdc(),
                                dc_brush,
                                null_brush,
                                ripple,
                                ox,
                                oy,
                                dpi_scale,
                                solid_hc,
                                hc_accent,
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

    /// Vẽ hào quang viền màn hình kiểu Siri / Agent Active Aura dọc 4 cạnh và 4 góc màn hình đích.
    /// # Safety
    /// Gọi trong `paint_fx` với `hdc` memory DC hợp lệ.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_screen_aura(
        hdc: windows::Win32::Graphics::Gdi::HDC,
        dc_brush: HGDIOBJ,
        mon_rect: RectPx,
        ox: i32,
        oy: i32,
        dpi: f32,
        intensity: f32,
        phase: f32,
        solid_hc: bool,
        hc_accent: u32,
    ) {
        let x0 = mon_rect.left - ox;
        let y0 = mon_rect.top - oy;
        let x1 = mon_rect.right - ox;
        let y1 = mon_rect.bottom - oy;
        let mw = (x1 - x0).max(1);
        let mh = (y1 - y0).max(1);

        let core_t = ((3.5 + 2.5 * intensity) * dpi).round().max(2.0) as i32;
        let glow_t = ((4.5 * intensity) * dpi).round().max(2.0) as i32;

        if solid_hc {
            let thick = (4.0 * dpi).round().max(3.0) as i32;
            let col = COLORREF(hc_accent);
            let edges = [
                RECT {
                    left: x0,
                    top: y0,
                    right: x1,
                    bottom: y0 + thick,
                },
                RECT {
                    left: x0,
                    top: y1 - thick,
                    right: x1,
                    bottom: y1,
                },
                RECT {
                    left: x0,
                    top: y0,
                    right: x0 + thick,
                    bottom: y1,
                },
                RECT {
                    left: x1 - thick,
                    top: y0,
                    right: x1,
                    bottom: y1,
                },
            ];
            unsafe {
                SetDCBrushColor(hdc, col);
                for rc in &edges {
                    FillRect(hdc, rc, HBRUSH(dc_brush.0));
                }
            }
            return;
        }

        const SLICES: i32 = 24;
        let shift = phase * 0.14;
        let dark_halo_base = (16_u8, 22_u8, 42_u8);

        for i in 0..SLICES {
            let t0 = i as f32 / SLICES as f32;
            let c_top = siri_gradient_rgb(t0 + shift);
            let c_bot = siri_gradient_rgb(0.5 - t0 + shift);
            let c_left = siri_gradient_rgb(0.75 + t0 * 0.5 + shift);
            let c_right = siri_gradient_rgb(0.25 + t0 * 0.5 + shift);

            let top_core = blend_rgb(dark_halo_base, c_top, 0.35 + 0.65 * intensity);
            let top_halo = blend_rgb(dark_halo_base, c_top, 0.22 + 0.35 * intensity);
            let bot_core = blend_rgb(dark_halo_base, c_bot, 0.35 + 0.65 * intensity);
            let bot_halo = blend_rgb(dark_halo_base, c_bot, 0.22 + 0.35 * intensity);
            let left_core = blend_rgb(dark_halo_base, c_left, 0.35 + 0.65 * intensity);
            let right_core = blend_rgb(dark_halo_base, c_right, 0.35 + 0.65 * intensity);

            let sx0 = x0 + (mw * i) / SLICES;
            let sx1 = (x0 + (mw * (i + 1)) / SLICES).max(sx0 + 1);
            let sy0 = y0 + (mh * i) / SLICES;
            let sy1 = (y0 + (mh * (i + 1)) / SLICES).max(sy0 + 1);

            unsafe {
                // Cạnh trên (core + soft halo)
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(top_core.0, top_core.1, top_core.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: sx0,
                        top: y0,
                        right: sx1,
                        bottom: y0 + core_t,
                    },
                    HBRUSH(dc_brush.0),
                );
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(top_halo.0, top_halo.1, top_halo.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: sx0,
                        top: y0 + core_t,
                        right: sx1,
                        bottom: y0 + core_t + glow_t,
                    },
                    HBRUSH(dc_brush.0),
                );

                // Cạnh dưới (core + soft halo)
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(bot_core.0, bot_core.1, bot_core.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: sx0,
                        top: y1 - core_t,
                        right: sx1,
                        bottom: y1,
                    },
                    HBRUSH(dc_brush.0),
                );
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(bot_halo.0, bot_halo.1, bot_halo.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: sx0,
                        top: y1 - core_t - glow_t,
                        right: sx1,
                        bottom: y1 - core_t,
                    },
                    HBRUSH(dc_brush.0),
                );

                // Cạnh trái & phải
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(left_core.0, left_core.1, left_core.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: x0,
                        top: sy0,
                        right: x0 + core_t,
                        bottom: sy1,
                    },
                    HBRUSH(dc_brush.0),
                );
                SetDCBrushColor(
                    hdc,
                    COLORREF(safe_rgb_bgr(right_core.0, right_core.1, right_core.2)),
                );
                FillRect(
                    hdc,
                    &RECT {
                        left: x1 - core_t,
                        top: sy0,
                        right: x1,
                        bottom: sy1,
                    },
                    HBRUSH(dc_brush.0),
                );
            }
        }

        // Nhấn sáng 4 góc màn hình (L-bracket ánh sáng Agent) để dễ nhận biết tức thì.
        let arm = (34.0 * dpi).round() as i32;
        let corner_t = (core_t + (2.0 * dpi).round() as i32).max(4);
        let corner_rgb = siri_gradient_rgb(shift + 0.08);
        let corner_col = COLORREF(safe_rgb_bgr(
            corner_rgb.0.saturating_add(40),
            corner_rgb.1.saturating_add(40),
            corner_rgb.2.saturating_add(40),
        ));
        let corners = [
            RECT {
                left: x0,
                top: y0,
                right: x0 + arm,
                bottom: y0 + corner_t,
            },
            RECT {
                left: x0,
                top: y0,
                right: x0 + corner_t,
                bottom: y0 + arm,
            },
            RECT {
                left: x1 - arm,
                top: y0,
                right: x1,
                bottom: y0 + corner_t,
            },
            RECT {
                left: x1 - corner_t,
                top: y0,
                right: x1,
                bottom: y0 + arm,
            },
            RECT {
                left: x0,
                top: y1 - corner_t,
                right: x0 + arm,
                bottom: y1,
            },
            RECT {
                left: x0,
                top: y1 - arm,
                right: x0 + corner_t,
                bottom: y1,
            },
            RECT {
                left: x1 - arm,
                top: y1 - corner_t,
                right: x1,
                bottom: y1,
            },
            RECT {
                left: x1 - corner_t,
                top: y1 - arm,
                right: x1,
                bottom: y1,
            },
        ];
        unsafe {
            SetDCBrushColor(hdc, corner_col);
            for rc in &corners {
                FillRect(hdc, rc, HBRUSH(dc_brush.0));
            }
        }
    }

    /// Vẽ đường cong lộ trình động, mũi tên chỉ hướng, đầu sao chổi, đánh số bước và vòng ngắm đích.
    /// # Safety
    /// Gọi trong `paint_fx` với `hdc` memory DC hợp lệ.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_trajectory_and_reticles(
        hdc: windows::Win32::Graphics::Gdi::HDC,
        dc_brush: HGDIOBJ,
        null_brush: HGDIOBJ,
        plan: &AgentPlanPreview,
        ox: i32,
        oy: i32,
        dpi: f32,
        progress: f32,
        fade: f32,
        phase: f32,
        solid_hc: bool,
        is_light: bool,
        hc_accent: u32,
        hc_bg: u32,
        hc_fg: u32,
    ) {
        if plan.waypoints.is_empty() {
            return;
        }

        let reveal_all = ease_out_cubic((progress / 0.78).clamp(0.0, 1.0));
        let seg_count = plan.waypoints.len();
        let multi_step = seg_count > 1;
        let mut prev_pt = plan.origin;

        // Chấm neo xuất phát tại vị trí con trỏ ban đầu (nếu có di chuyển xa > 18 px).
        if let Some(first) = plan.waypoints.first() {
            let d0 = ((first.x - prev_pt.0) as f32).hypot((first.y - prev_pt.1) as f32);
            if d0 > 18.0 {
                let sx = prev_pt.0 - ox;
                let sy = prev_pt.1 - oy;
                let r = (5.0 * dpi).round().max(4.0) as i32;
                let col = if solid_hc {
                    COLORREF(hc_accent)
                } else {
                    let rgb = siri_gradient_rgb(phase * 0.14);
                    COLORREF(safe_rgb_bgr(rgb.0, rgb.1, rgb.2))
                };
                if let Some(pen) = OwnedGdiObj::new(HGDIOBJ(
                    unsafe { CreatePen(PS_SOLID, (2.0 * dpi).round().max(2.0) as i32, col) }.0,
                )) {
                    let _sp = SelectObjGuard::select(hdc, pen.raw());
                    let _sb = SelectObjGuard::select(hdc, null_brush);
                    unsafe {
                        let _ = Ellipse(hdc, sx - r, sy - r, sx + r, sy + r);
                    }
                }
            }
        }

        let mut comet_pos: Option<(i32, i32, (u8, u8, u8))> = None;

        for (idx, wp) in plan.waypoints.iter().enumerate() {
            let seg_start = idx as f32 / seg_count as f32;
            let seg_end = (idx + 1) as f32 / seg_count as f32;
            let seg_t = ((reveal_all - seg_start) / (seg_end - seg_start)).clamp(0.0, 1.0);
            if seg_t <= 0.001 {
                prev_pt = (wp.x, wp.y);
                continue;
            }

            let base_rgb = wp.kind.accent_rgb();
            let glow_base = if is_light {
                (215_u8, 228_u8, 248_u8)
            } else {
                (18_u8, 26_u8, 52_u8)
            };
            let glow_rgb = blend_rgb(glow_base, base_rgb, 0.52 * fade);
            let core_rgb = blend_rgb((255, 255, 255), base_rgb, 0.62);

            let glow_col = if solid_hc {
                COLORREF(hc_bg)
            } else {
                COLORREF(safe_rgb_bgr(glow_rgb.0, glow_rgb.1, glow_rgb.2))
            };
            let core_col = if solid_hc {
                COLORREF(hc_accent)
            } else {
                COLORREF(safe_rgb_bgr(core_rgb.0, core_rgb.1, core_rgb.2))
            };

            let dist = ((wp.x - prev_pt.0) as f32).hypot((wp.y - prev_pt.1) as f32);
            if dist > 14.0 {
                let ctrl = compute_curve_control(prev_pt, (wp.x, wp.y));
                let p0f = (prev_pt.0 as f32, prev_pt.1 as f32);
                let p1f = (wp.x as f32, wp.y as f32);
                let samples = ((dist / 14.0).round() as usize).clamp(14, 48);

                // Lớp 1: hào quang mềm dưới đường đi.
                let outer_w = (7.0 * dpi * fade.max(0.45)).round().max(4.0) as i32;
                if let Some(outer_pen) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, outer_w, glow_col) }.0))
                {
                    let _sp = SelectObjGuard::select(hdc, outer_pen.raw());
                    let mut started = false;
                    for s in 0..=samples {
                        let u = (s as f32 / samples as f32) * seg_t;
                        let (px, py) = quadratic_bezier_point(p0f, ctrl, p1f, u);
                        let lx = px.round() as i32 - ox;
                        let ly = py.round() as i32 - oy;
                        unsafe {
                            if !started {
                                let _ = MoveToEx(hdc, lx, ly, None);
                                started = true;
                            } else {
                                let _ = LineTo(hdc, lx, ly);
                            }
                        }
                    }
                }

                // Lớp 2: nét sáng chính dạng đoạn chạy động (animated dashes) theo chiều di chuyển.
                let inner_w = (3.0 * dpi).round().max(2.0) as i32;
                if let Some(inner_pen) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, inner_w, core_col) }.0))
                {
                    let _sp = SelectObjGuard::select(hdc, inner_pen.raw());
                    let dash_cycles = (dist / (22.0 * dpi)).clamp(3.0, 26.0);
                    let dash_shift = phase * 0.85;
                    for s in 0..samples {
                        let u0 = (s as f32 / samples as f32) * seg_t;
                        let u1 = ((s + 1) as f32 / samples as f32) * seg_t;
                        let wave = ((u0 * dash_cycles) - dash_shift).rem_euclid(1.0);
                        // Nét đứt 68% sáng, 32% khoảng trống tạo cảm giác luồng năng lượng chảy tới đích.
                        if wave > 0.68 {
                            continue;
                        }
                        let (x0, y0) = quadratic_bezier_point(p0f, ctrl, p1f, u0);
                        let (x1, y1) = quadratic_bezier_point(p0f, ctrl, p1f, u1);
                        unsafe {
                            let _ =
                                MoveToEx(hdc, x0.round() as i32 - ox, y0.round() as i32 - oy, None);
                            let _ = LineTo(hdc, x1.round() as i32 - ox, y1.round() as i32 - oy);
                        }
                    }
                }

                // Lớp 3: các mũi tên chỉ hướng trượt dọc theo đường cong.
                let arrow_count = ((dist / (110.0 * dpi)).floor() as i32).clamp(1, 5);
                let arrow_size = (8.5 * dpi).max(6.0);
                let arrow_flow = (phase * 0.28).rem_euclid(1.0 / (arrow_count as f32 + 1.0));
                for a in 0..arrow_count {
                    let base_u = (a as f32 + 0.65) / (arrow_count as f32 + 0.4) + arrow_flow;
                    let u = base_u.rem_euclid(1.0);
                    if u > seg_t || u < 0.08 || u > 0.94 {
                        continue;
                    }
                    let (ax, ay) = quadratic_bezier_point(p0f, ctrl, p1f, u);
                    let (tx, ty) = quadratic_bezier_tangent(p0f, ctrl, p1f, u);
                    let tlen = tx.hypot(ty).max(0.001);
                    let ux = tx / tlen;
                    let uy = ty / tlen;
                    let px = -uy;
                    let py = ux;

                    let tip_x = (ax + ux * arrow_size * 0.6).round() as i32 - ox;
                    let tip_y = (ay + uy * arrow_size * 0.6).round() as i32 - oy;
                    let left_x =
                        (ax - ux * arrow_size * 0.7 + px * arrow_size * 0.55).round() as i32 - ox;
                    let left_y =
                        (ay - uy * arrow_size * 0.7 + py * arrow_size * 0.55).round() as i32 - oy;
                    let right_x =
                        (ax - ux * arrow_size * 0.7 - px * arrow_size * 0.55).round() as i32 - ox;
                    let right_y =
                        (ay - uy * arrow_size * 0.7 - py * arrow_size * 0.55).round() as i32 - oy;

                    let tri = [
                        POINT { x: tip_x, y: tip_y },
                        POINT {
                            x: left_x,
                            y: left_y,
                        },
                        POINT {
                            x: right_x,
                            y: right_y,
                        },
                    ];
                    unsafe {
                        SetDCBrushColor(hdc, core_col);
                        SetDCPenColor(hdc, core_col);
                        let _ = Polygon(hdc, &tri);
                    }
                }

                // Cập nhật vị trí đầu sao chổi ở mũi đường dẫn đang mở rộng.
                let (cx, cy) = quadratic_bezier_point(p0f, ctrl, p1f, seg_t);
                comet_pos = Some((cx.round() as i32 - ox, cy.round() as i32 - oy, base_rgb));
            }

            // Vẽ vòng ngắm mục tiêu (Target Reticle) tại mỗi waypoint đã tới lượt.
            let tx = wp.x - ox;
            let ty = wp.y - oy;
            let lock_t = ease_out_cubic(seg_t);
            let outer_r = ((34.0 - 17.0 * lock_t) * dpi).round().max(11.0) as i32;
            let inner_r = ((6.5 + 1.5 * (phase * 2.2).sin()) * dpi).round().max(4.0) as i32;

            // Vòng ngoài hội tụ vào mục tiêu
            let ring_w = (2.5 * dpi).round().max(2.0) as i32;
            if let Some(ring_pen) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, ring_w, core_col) }.0))
            {
                let _sp = SelectObjGuard::select(hdc, ring_pen.raw());
                let _sb = SelectObjGuard::select(hdc, null_brush);
                unsafe {
                    let _ = Ellipse(hdc, tx - outer_r, ty - outer_r, tx + outer_r, ty + outer_r);
                }

                // 4 ngoặc vuông khóa mục tiêu ở 4 góc vòng ngắm
                let b_off = outer_r + (4.0 * dpi).round() as i32;
                let b_len = (7.0 * dpi).round().max(5.0) as i32;
                let brackets = [
                    // Trên-trái
                    (
                        tx - b_off,
                        ty - b_off + b_len,
                        tx - b_off,
                        ty - b_off,
                        tx - b_off + b_len,
                        ty - b_off,
                    ),
                    // Trên-phải
                    (
                        tx + b_off - b_len,
                        ty - b_off,
                        tx + b_off,
                        ty - b_off,
                        tx + b_off,
                        ty - b_off + b_len,
                    ),
                    // Dưới-phải
                    (
                        tx + b_off,
                        ty + b_off - b_len,
                        tx + b_off,
                        ty + b_off,
                        tx + b_off - b_len,
                        ty + b_off,
                    ),
                    // Dưới-trái
                    (
                        tx - b_off + b_len,
                        ty + b_off,
                        tx - b_off,
                        ty + b_off,
                        tx - b_off,
                        ty + b_off - b_len,
                    ),
                ];
                for &(ax, ay, bx, by, cx, cy) in &brackets {
                    unsafe {
                        let _ = MoveToEx(hdc, ax, ay, None);
                        let _ = LineTo(hdc, bx, by);
                        let _ = LineTo(hdc, cx, cy);
                    }
                }
            }

            // Nếu là cuộn trang -> vẽ thêm mũi tên chỉ hướng cuộn nổi bật quanh tâm.
            if let AgentStepKind::Scroll { dx, dy } = wp.kind {
                let dir_x = dx.signum() as f32;
                let dir_y = (-dy.signum()) as f32; // dy > 0 là cuộn lên (mũi tên hướng lên = -Y màn hình)
                let pulse = ((phase * 3.2).sin() * 4.0 * dpi).round() as i32;
                let ax = tx + (dir_x * (24.0 * dpi)) as i32 + (dir_x * pulse as f32) as i32;
                let ay = ty + (dir_y * (24.0 * dpi)) as i32 + (dir_y * pulse as f32) as i32;
                let sz = (10.0 * dpi).round().max(7.0) as i32;
                let px = -dir_y;
                let py = dir_x;
                let tri = [
                    POINT {
                        x: ax + (dir_x * sz as f32) as i32,
                        y: ay + (dir_y * sz as f32) as i32,
                    },
                    POINT {
                        x: ax - (dir_x * (sz as f32 * 0.4)) as i32
                            + (px * (sz as f32 * 0.8)) as i32,
                        y: ay - (dir_y * (sz as f32 * 0.4)) as i32
                            + (py * (sz as f32 * 0.8)) as i32,
                    },
                    POINT {
                        x: ax
                            - (dir_x * (sz as f32 * 0.4)) as i32
                            - (px * (sz as f32 * 0.8)) as i32,
                        y: ay
                            - (dir_y * (sz as f32 * 0.4)) as i32
                            - (py * (sz as f32 * 0.8)) as i32,
                    },
                ];
                unsafe {
                    SetDCBrushColor(hdc, core_col);
                    SetDCPenColor(hdc, core_col);
                    let _ = Polygon(hdc, &tri);
                }
            }

            // Đánh số bước `1`, `2`, `3` rõ ràng khi lộ trình có nhiều bước (kéo thả / Macro chuỗi).
            if multi_step {
                let badge_r = (12.0 * dpi).round().max(10.0) as i32;
                let pill_bg = if solid_hc {
                    COLORREF(hc_bg)
                } else if is_light {
                    COLORREF(safe_rgb_bgr(245, 248, 255))
                } else {
                    COLORREF(safe_rgb_bgr(14, 18, 32))
                };
                let num_fg = if solid_hc {
                    COLORREF(hc_fg)
                } else if is_light {
                    COLORREF(safe_rgb_bgr(14, 20, 34))
                } else {
                    COLORREF(safe_rgb_bgr(255, 255, 255))
                };
                unsafe {
                    SetDCBrushColor(hdc, pill_bg);
                    SetDCPenColor(hdc, core_col);
                    let _ = Ellipse(hdc, tx - badge_r, ty - badge_r, tx + badge_r, ty + badge_r);
                }
                let font_px = (13.0 * dpi).round().max(11.0) as i32;
                if let Some(font) = OwnedGdiObj::new(HGDIOBJ(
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
                            FONT_CHARSET(1),
                            FONT_OUTPUT_PRECISION(0),
                            FONT_CLIP_PRECISION(0),
                            FONT_QUALITY(5),
                            0,
                            w!("Segoe UI"),
                        )
                    }
                    .0,
                )) {
                    let _sf = SelectObjGuard::select(hdc, font.raw());
                    let mut rc = RECT {
                        left: tx - badge_r,
                        top: ty - badge_r,
                        right: tx + badge_r,
                        bottom: ty + badge_r,
                    };
                    let mut wide: Vec<u16> = format!("{}", idx + 1).encode_utf16().collect();
                    unsafe {
                        SetBkMode(hdc, TRANSPARENT);
                        SetTextColor(hdc, num_fg);
                        DrawTextW(
                            hdc,
                            &mut wide,
                            &mut rc,
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                        );
                    }
                }
            } else {
                // Điểm phát sáng lõi tại tâm mục tiêu (1 bước)
                unsafe {
                    SetDCBrushColor(hdc, core_col);
                    SetDCPenColor(hdc, COLORREF(safe_rgb_bgr(255, 255, 255)));
                    let _ = Ellipse(hdc, tx - inner_r, ty - inner_r, tx + inner_r, ty + inner_r);
                }
            }

            prev_pt = (wp.x, wp.y);
        }

        // Vẽ đầu sao chổi phát sáng ở đầu mũi đường dẫn trong lúc đang quét tới đích.
        if reveal_all < 0.99
            && let Some((cx, cy, rgb)) = comet_pos
        {
            let halo_r = (11.0 * dpi).round().max(8.0) as i32;
            let core_r = (5.0 * dpi).round().max(4.0) as i32;
            let halo_col = if solid_hc {
                COLORREF(hc_accent)
            } else {
                COLORREF(safe_rgb_bgr(rgb.0, rgb.1, rgb.2))
            };
            let _sb = SelectObjGuard::select(hdc, dc_brush);
            unsafe {
                SetDCBrushColor(hdc, halo_col);
                SetDCPenColor(hdc, halo_col);
                let _ = Ellipse(hdc, cx - halo_r, cy - halo_r, cx + halo_r, cy + halo_r);

                SetDCBrushColor(hdc, COLORREF(safe_rgb_bgr(255, 255, 255)));
                SetDCPenColor(hdc, COLORREF(safe_rgb_bgr(255, 255, 255)));
                let _ = Ellipse(hdc, cx - core_r, cy - core_r, cx + core_r, cy + core_r);
            }
        }
    }

    /// Vẽ nhãn hành động nổi (Floating Action Badge) cạnh điểm đích kèm thanh tiến trình đếm ngược.
    /// # Safety
    /// Gọi trong `paint_fx` với `hdc` memory DC hợp lệ.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_action_badge(
        hdc: windows::Win32::Graphics::Gdi::HDC,
        dc_brush: HGDIOBJ,
        target_x: i32,
        target_y: i32,
        kind: AgentStepKind,
        title: &str,
        progress: f32,
        work_bounds: RectPx,
        ox: i32,
        oy: i32,
        scale: f32,
        solid_hc: bool,
        is_light: bool,
        hc_accent: u32,
        hc_bg: u32,
        hc_fg: u32,
    ) {
        let icon = kind.badge_icon();
        let text = format!("{icon}  {title}");
        let char_count = text.chars().count().min(36) as f32;
        let badge_w = ((34.0 + char_count * 8.2) * scale)
            .clamp(112.0 * scale, 310.0 * scale)
            .round() as i32;
        let badge_h = (34.0 * scale).round().max(28.0) as i32;

        let rect_scr = compute_badge_rect(target_x, target_y, badge_w, badge_h, work_bounds, scale);
        let x0 = rect_scr.left - ox;
        let y0 = rect_scr.top - oy;
        let x1 = rect_scr.right - ox;
        let y1 = rect_scr.bottom - oy;
        let radius = (badge_h / 2).max(12);

        let accent_rgb = kind.accent_rgb();
        let (bg_col, fg_col, border_col, bar_col) = if solid_hc {
            (
                COLORREF(hc_bg),
                COLORREF(hc_fg),
                COLORREF(hc_accent),
                COLORREF(hc_accent),
            )
        } else if is_light {
            (
                COLORREF(safe_rgb_bgr(244, 248, 255)),
                COLORREF(safe_rgb_bgr(14, 20, 34)),
                COLORREF(safe_rgb_bgr(accent_rgb.0, accent_rgb.1, accent_rgb.2)),
                COLORREF(safe_rgb_bgr(accent_rgb.0, accent_rgb.1, accent_rgb.2)),
            )
        } else {
            (
                COLORREF(safe_rgb_bgr(14, 19, 34)),
                COLORREF(safe_rgb_bgr(246, 250, 255)),
                COLORREF(safe_rgb_bgr(accent_rgb.0, accent_rgb.1, accent_rgb.2)),
                COLORREF(safe_rgb_bgr(accent_rgb.0, accent_rgb.1, accent_rgb.2)),
            )
        };

        let pen_w = if solid_hc { 3 } else { 2 };
        if let Some(pen) =
            OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, pen_w, border_col) }.0))
        {
            let _sp = SelectObjGuard::select(hdc, pen.raw());
            let _sb = SelectObjGuard::select(hdc, dc_brush);
            unsafe {
                SetDCBrushColor(hdc, bg_col);
                let _ = RoundRect(hdc, x0, y0, x1, y1, radius, radius);
            }
        }

        // Thanh tiến trình chạy ngang ở đáy pill thể hiện thời gian gợi ý sắp thực thi.
        let pad_x = (12.0 * scale).round() as i32;
        let bar_h = (3.0 * scale).round().max(2.0) as i32;
        let bar_total = (x1 - x0 - pad_x * 2).max(8);
        let bar_fill = ((bar_total as f32) * progress.clamp(0.08, 1.0)).round() as i32;
        let bar_rc = RECT {
            left: x0 + pad_x,
            top: y1 - bar_h - 3,
            right: x0 + pad_x + bar_fill,
            bottom: y1 - 3,
        };
        unsafe {
            SetDCBrushColor(hdc, bar_col);
            FillRect(hdc, &bar_rc, HBRUSH(dc_brush.0));
        }

        let font_px = (13.5 * scale).round().max(12.0) as i32;
        if let Some(font) = OwnedGdiObj::new(HGDIOBJ(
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
                    FONT_CHARSET(1),
                    FONT_OUTPUT_PRECISION(0),
                    FONT_CLIP_PRECISION(0),
                    FONT_QUALITY(5),
                    0,
                    w!("Segoe UI"),
                )
            }
            .0,
        )) {
            let _sf = SelectObjGuard::select(hdc, font.raw());
            let mut text_rc = RECT {
                left: x0 + pad_x,
                top: y0 + 2,
                right: x1 - pad_x,
                bottom: y1 - bar_h - 3,
            };
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            unsafe {
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, fg_col);
                DrawTextW(
                    hdc,
                    &mut wide,
                    &mut text_rc,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
        }
    }

    /// Vẽ hiệu ứng sóng lan tỏa đa vòng (Click / Drop / Scroll / Action Ripple) khi Agent thực thi.
    /// # Safety
    /// Gọi trong `paint_fx` với `hdc` memory DC hợp lệ.
    #[allow(clippy::too_many_arguments)]
    unsafe fn draw_impact_ripple(
        hdc: windows::Win32::Graphics::Gdi::HDC,
        dc_brush: HGDIOBJ,
        null_brush: HGDIOBJ,
        ripple: &super::ActiveRipple,
        ox: i32,
        oy: i32,
        dpi: f32,
        solid_hc: bool,
        hc_accent: u32,
    ) {
        let p = ripple.progress();
        let cx = ripple.x - ox;
        let cy = ripple.y - oy;
        let base_rgb = ripple.kind.accent_rgb();
        let rings = match ripple.kind {
            AgentStepKind::DoubleClick | AgentStepKind::Drag => 3_usize,
            _ => 2_usize,
        };

        for idx in 0..rings {
            let delay = idx as f32 * 0.17;
            let local_t = ((p - delay) / (1.0 - delay).max(0.1)).clamp(0.0, 1.0);
            if local_t <= 0.0 || local_t >= 1.0 {
                continue;
            }
            let eased = ease_out_cubic(local_t);
            let fade = (1.0 - local_t).clamp(0.0, 1.0);
            let r = ((8.0 + 44.0 * eased) * dpi).round().max(4.0) as i32;
            let pen_w = ((3.5 * fade + 1.0) * dpi).round().max(1.0) as i32;

            let col = if solid_hc {
                COLORREF(hc_accent)
            } else {
                let rgb = blend_rgb((18, 26, 48), base_rgb, 0.25 + 0.75 * fade);
                COLORREF(safe_rgb_bgr(rgb.0, rgb.1, rgb.2))
            };
            if let Some(pen) =
                OwnedGdiObj::new(HGDIOBJ(unsafe { CreatePen(PS_SOLID, pen_w, col) }.0))
            {
                let _sp = SelectObjGuard::select(hdc, pen.raw());
                let _sb = SelectObjGuard::select(hdc, null_brush);
                unsafe {
                    let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
                }
            }
        }

        // Chớp sáng ngắn ở tâm ngay khoảnh khắc Agent bấm/thả.
        if p < 0.35 {
            let flash_t = 1.0 - (p / 0.35);
            let fr = ((9.0 * flash_t + 3.0) * dpi).round().max(3.0) as i32;
            let flash_col = if solid_hc {
                COLORREF(hc_accent)
            } else {
                let rgb = blend_rgb(base_rgb, (255, 255, 255), 0.65 * flash_t);
                COLORREF(safe_rgb_bgr(rgb.0, rgb.1, rgb.2))
            };
            let _sb = SelectObjGuard::select(hdc, dc_brush);
            unsafe {
                SetDCBrushColor(hdc, flash_col);
                SetDCPenColor(hdc, flash_col);
                let _ = Ellipse(hdc, cx - fr, cy - fr, cx + fr, cy + fr);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smooth_path_starts_near_origin_and_ends_at_exact_target() {
        let pts = sample_smooth_path((100, 100), (900, 500), 8);
        assert!(pts.len() >= 4);
        assert_eq!(pts.last().copied(), Some((900, 500)));

        // Đoạn rất ngắn đi thẳng đích
        let tiny = sample_smooth_path((400, 400), (402, 401), 8);
        assert_eq!(tiny, vec![(402, 401)]);
    }

    #[test]
    fn badge_flips_inside_screen_edges_including_negative_monitor() {
        let bounds = RectPx::new(-1920, 0, 0, 1080);
        // Gần mép phải & trên cùng của màn hình tọa độ âm -> phải tự lật sang trái và xuống dưới.
        let rc = compute_badge_rect(-20, 15, 180, 36, bounds, 1.0);
        assert!(rc.left >= bounds.left);
        assert!(rc.right <= bounds.right);
        assert!(rc.top >= bounds.top);
        assert!(rc.bottom <= bounds.bottom);
    }

    #[test]
    fn anim_state_becomes_idle_after_preview_and_ripple_complete() {
        let mut st = AgentFxAnimState::default();
        assert!(!st.is_active());

        st.start_plan(AgentPlanPreview {
            origin: (100, 100),
            waypoints: vec![AgentWaypoint {
                x: 600,
                y: 400,
                kind: AgentStepKind::Click,
                label: "Nhấp chuột".to_string(),
            }],
            action_title: "Nhấp chuột".to_string(),
            preview_ms: 350,
        });
        assert!(st.is_active());

        st.trigger_impact(AgentImpactEvent {
            x: 600,
            y: 400,
            kind: AgentStepKind::Click,
            label: "Nhấp chuột".to_string(),
        });

        // Chạy mô phỏng ~2.5 giây: toàn bộ preview, ripple và hào quang phải tắt sạch về 0% CPU.
        for _ in 0..160 {
            st.step(0.016);
        }
        assert!(!st.is_active());
        assert_eq!(st.aura_intensity(), 0.0);
    }

    #[test]
    fn safe_rgb_never_collides_with_magenta_color_key() {
        assert_ne!(safe_rgb_bgr(255, 0, 255), 0x00FF_00FF);
    }
}
