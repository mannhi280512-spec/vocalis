//! Thanh trạng thái **Dynamic Island** nằm chính giữa cạnh trên màn hình chính (Win32 thuần,
//! click-through, không cướp focus, đa DPI, siêu nhẹ trên Intel UHD 630).
//!
//! Hành vi chính:
//! - Khi `Sleeping` / không có tiếng nói hoặc lệnh mới trong 3 giây: thu gọn về dạng pill nhỏ
//!   (`~144×30 px` @ 96 DPI), rồi mờ dần (fade-out) và trượt nhẹ lên mép trên, tắt timer để CPU = 0%.
//! - Khi có wake word / VAD / chuyển chế độ / mở Mouse Grid: hiện lại tức thì (fade-in ~150 ms).
//! - Khi đang nghe / đọc chính tả / nói: mở rộng mượt cân đối sang hai bên trái–phải (giới hạn tối đa
//!   60% chiều rộng màn hình), vẽ dải sáng gradient kiểu Siri & sóng âm 7 cột phập phồng theo RMS micro thực.
//! - Khi Windows bật High Contrast (hoặc chọn theme High Contrast): tự tắt fade-out ẩn & tắt gradient Siri,
//!   chuyển về nền đặc tương phản cao với viền rõ 2 px.

use core_common::{Lang, MicStatus, ModeSummary};

/// Vị trí neo của thanh trạng thái (mặc định `TopCenter` kiểu Dynamic Island).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayPosition {
    TopCenter,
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
            "top-right" | "top_right" => Self::TopRight,
            "bottom-right" | "bottom_right" => Self::BottomRight,
            "bottom-left" | "bottom_left" => Self::BottomLeft,
            _ => Self::TopCenter,
        }
    }
}

/// Giao diện của Dynamic Island (đồng bộ với Settings & tự về màu đặc khi Windows bật High Contrast).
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

/// Trạng thái hiển thị của Dynamic Island.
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
    /// Đang có tiếng nói vượt ngưỡng VAD (đánh thức Dynamic Island & kích hoạt sóng âm).
    pub speaking: bool,
    /// Mức âm lượng micro chuẩn hóa `0.0..=1.0`.
    pub mic_rms: f32,
    /// Agent đang gợi ý đường đi hoặc thực thi thao tác (tăng cường hào quang Dynamic Island).
    pub agent_active: bool,
    /// Nhãn mô tả ngắn đường đi / hành động Agent đang chạy (vd: `"Kéo thả · 2 bước"`).
    pub agent_action: String,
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
            position: OverlayPosition::TopCenter,
            scale: 1.25,
            theme: OverlayTheme::LiquidGlassDark,
            high_contrast: true,
            follow_system_hc: true,
            speaking: false,
            mic_rms: 0.0,
            agent_active: false,
            agent_action: String::new(),
        }
    }
}

/// Chuyển bộ màu RGB sang định dạng `COLORREF` của Win32 (`0x00BBGGRR`).
#[must_use]
const fn rgb_bgr(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

#[must_use]
fn blend_rgb(a: (u8, u8, u8), b: (u8, u8, u8), t: f32) -> (u8, u8, u8) {
    let k = t.clamp(0.0, 1.0);
    let r = a.0 as f32 + (b.0 as f32 - a.0 as f32) * k;
    let g = a.1 as f32 + (b.1 as f32 - a.1 as f32) * k;
    let bl = a.2 as f32 + (b.2 as f32 - a.2 as f32) * k;
    (r.round() as u8, g.round() as u8, bl.round() as u8)
}

/// Dải màu tuần hoàn phong cách Siri / Apple Intelligence: Cyan → Xanh điện → Tím → Hồng dịu → Cyan.
#[must_use]
fn siri_gradient_rgb(t: f32) -> (u8, u8, u8) {
    let u = t.rem_euclid(1.0);
    const C0: (u8, u8, u8) = (0, 226, 255); // Cyan
    const C1: (u8, u8, u8) = (84, 132, 255); // Electric Blue
    const C2: (u8, u8, u8) = (176, 92, 255); // Violet
    const C3: (u8, u8, u8) = (255, 102, 190); // Soft Rose Pink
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

/// Chiều cao chuẩn hóa (`0.14..=1.0`) cho 7 cột sóng âm Siri phản ứng theo RMS micro thực tế.
#[must_use]
fn waveform_bar_heights(phase: f32, smoothed_rms: f32, speaking: bool) -> [f32; 7] {
    const ENVELOPE: [f32; 7] = [0.42, 0.68, 0.90, 1.00, 0.90, 0.68, 0.42];
    let voice_energy = (smoothed_rms * 4.5).clamp(0.0, 1.0);
    let mut out = [0.2_f32; 7];
    for (i, env) in ENVELOPE.iter().enumerate() {
        let idx = i as f32;
        let wave_a = (phase * 2.4 + idx * 0.92).sin() * 0.5 + 0.5;
        let wave_b = (phase * 1.5 - idx * 0.65).cos() * 0.5 + 0.5;
        let organic = 0.65 * wave_a + 0.35 * wave_b;
        let base_idle = 0.18 + 0.18 * organic;
        let reactive = if speaking || voice_energy > 0.03 {
            voice_energy * (0.35 + 0.65 * organic)
        } else {
            0.0
        };
        out[i] = ((base_idle + reactive) * env).clamp(0.14, 1.0);
    }
    out
}

/// Bộ màu & độ trong suốt đã tính sẵn cho Dynamic Island (thuần logic, test được mọi OS).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct PillVisuals {
    alpha: u8,
    bg_rgb: (u8, u8, u8),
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
            "GÕ",
            "Đang đọc chính tả",
            if light_glass {
                rgb_bgr(24, 114, 236)
            } else {
                rgb_bgr(104, 184, 255)
            },
        ),
        ModeSummary::Grid => (
            "⊞",
            "Lưới chuột",
            if light_glass {
                rgb_bgr(202, 124, 0)
            } else {
                rgb_bgr(255, 212, 72)
            },
        ),
        ModeSummary::Confirm => (
            "⚠",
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

    // Ưu tiên tuyệt đối: Windows bật High Contrast → nền đặc opaque 255, tắt gradient Siri & tắt ẩn.
    if state.follow_system_hc && system_hc {
        let (win_bg, win_fg, win_hl) = sys_colors.unwrap_or((
            rgb_bgr(0, 0, 0),
            rgb_bgr(255, 255, 255),
            rgb_bgr(255, 224, 0),
        ));
        return PillVisuals {
            alpha: 255,
            bg_rgb: (
                (win_bg & 0xFF) as u8,
                ((win_bg >> 8) & 0xFF) as u8,
                ((win_bg >> 16) & 0xFF) as u8,
            ),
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
            bg_rgb: (10, 10, 10),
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
            let alpha = if state.high_contrast { 238 } else { 222 };
            let bg = (242, 246, 254);
            PillVisuals {
                alpha,
                bg_rgb: bg,
                bg_bgr: rgb_bgr(bg.0, bg.1, bg.2),
                fg_bgr: rgb_bgr(14, 20, 34),
                sub_bgr: rgb_bgr(24, 70, 152),
                border_bgr: rgb_bgr(164, 184, 214),
                specular_bgr: Some(rgb_bgr(255, 255, 255)),
                accent_bgr,
                border_px: 1,
                solid_high_contrast: false,
            }
        }
        OverlayTheme::LiquidGlassDark => {
            let alpha = if state.high_contrast { 236 } else { 218 };
            let bg = (14, 18, 30);
            PillVisuals {
                alpha,
                bg_rgb: bg,
                bg_bgr: rgb_bgr(bg.0, bg.1, bg.2),
                fg_bgr: rgb_bgr(246, 250, 255),
                sub_bgr: rgb_bgr(192, 218, 255),
                border_bgr: rgb_bgr(110, 136, 178),
                specular_bgr: Some(rgb_bgr(210, 230, 255)),
                accent_bgr,
                border_px: 1,
                solid_high_contrast: false,
            }
        }
    }
}

/// Mục tiêu kích thước, độ mờ và hiệu ứng của Dynamic Island ở thời điểm hiện tại.
#[derive(Debug, Clone, Copy, PartialEq)]
struct IslandTarget {
    width: f32,
    height: f32,
    alpha: f32,
    y_offset: f32,
    compact: bool,
    siri_glow: bool,
    agent_boost: bool,
    can_idle_hide: bool,
}

/// Tính kích thước/alpha mục tiêu cho Dynamic Island (thuần logic, test được mọi OS).
#[must_use]
fn compute_island_target(
    state: &StatusBarState,
    monitor_w_px: i32,
    dpi_scale: f32,
    vis: PillVisuals,
    idle_expired: bool,
) -> IslandTarget {
    let dpi = dpi_scale.max(1.0);
    let s = state.scale.clamp(0.85, 2.2) * dpi;
    let has_mic_error = !matches!(state.mic_status, MicStatus::Ok { .. });
    let has_sub = !state.partial.is_empty()
        || !state.last_command.is_empty()
        || (state.agent_active && !state.agent_action.is_empty());
    let is_listening_mode = matches!(
        state.mode,
        ModeSummary::Command | ModeSummary::Dictation | ModeSummary::Confirm
    );
    let is_grid_mode = state.mode == ModeSummary::Grid;

    // Thu gọn khi Sleep/Paused và không có tiếng nói, không có lệnh mới, không lỗi mic, không có hiệu ứng Agent.
    let is_compact_idle = !state.speaking
        && !state.agent_active
        && !has_sub
        && !has_mic_error
        && !is_listening_mode
        && !is_grid_mode;

    let compact_w = (144.0 * dpi).round();
    let compact_h = (30.0 * dpi).round();

    // Giới hạn tối đa 60% chiều rộng màn hình (nằm trong chuẩn 50%–65%, không bao giờ tràn 100%).
    let max_w = ((monitor_w_px.max(640) as f32) * 0.60)
        .round()
        .max(compact_w + 120.0 * dpi);

    if is_compact_idle {
        // Khi Windows High Contrast hoặc theme High Contrast đang bật → không bao giờ ẩn hoàn toàn.
        if idle_expired && !vis.solid_high_contrast {
            return IslandTarget {
                width: compact_w,
                height: compact_h,
                alpha: 0.0,
                y_offset: -14.0 * dpi,
                compact: true,
                siri_glow: false,
                agent_boost: false,
                can_idle_hide: true,
            };
        }
        let w = if vis.solid_high_contrast {
            (184.0 * dpi).round().min(max_w)
        } else {
            compact_w
        };
        let h = if vis.solid_high_contrast {
            (36.0 * dpi).round()
        } else {
            compact_h
        };
        return IslandTarget {
            width: w,
            height: h,
            alpha: f32::from(vis.alpha),
            y_offset: 0.0,
            compact: true,
            siri_glow: false,
            agent_boost: false,
            can_idle_hide: !vis.solid_high_contrast,
        };
    }

    // Trạng thái mở rộng cân đối hai bên (đang nghe / nói / partial text / lưới chuột / Agent đang hoạt động).
    let sub_chars = state
        .partial
        .chars()
        .count()
        .max(state.last_command.chars().count())
        .max(if state.agent_active {
            state.agent_action.chars().count() + 2
        } else {
            0
        });
    let base_w = if is_listening_mode || state.speaking || state.agent_active {
        336.0 * s
    } else {
        290.0 * s
    };
    let text_extra = (sub_chars as f32) * 8.4 * s;
    let speech_pulse = if state.speaking || state.agent_active {
        24.0 * dpi
    } else {
        0.0
    };
    let min_exp_w = (260.0 * dpi).min(max_w);
    let width = (base_w + text_extra + speech_pulse)
        .clamp(min_exp_w, max_w)
        .round();
    let height = if has_sub {
        (68.0 * s).round()
    } else {
        (46.0 * s).round()
    };

    IslandTarget {
        width,
        height,
        alpha: f32::from(vis.alpha),
        y_offset: 0.0,
        compact: false,
        siri_glow: (is_listening_mode || state.speaking || state.agent_active)
            && !vis.solid_high_contrast,
        agent_boost: state.agent_active,
        can_idle_hide: false,
    }
}

/// Trạng thái nội suy mượt (ease-out / spring ~60 fps khi đang biến đổi, 0% CPU khi đứng yên).
#[derive(Debug, Clone, Copy)]
struct IslandAnim {
    width: f32,
    height: f32,
    alpha: f32,
    y_offset: f32,
    smoothed_rms: f32,
    siri_phase: f32,
}

impl IslandAnim {
    #[must_use]
    fn from_target(t: IslandTarget) -> Self {
        Self {
            width: t.width,
            height: t.height,
            alpha: t.alpha,
            y_offset: t.y_offset,
            smoothed_rms: 0.0,
            siri_phase: 0.0,
        }
    }

    /// Tiến một bước animation `dt_secs`. Trả về `(transitioning, visual_changed)`.
    fn step(
        &mut self,
        dt_secs: f32,
        target: IslandTarget,
        raw_rms: f32,
        speaking: bool,
    ) -> (bool, bool) {
        let dt = dt_secs.clamp(0.004, 0.1);
        let prev_w = self.width.round() as i32;
        let prev_h = self.height.round() as i32;
        let prev_a = self.alpha.round() as i32;
        let prev_y = self.y_offset.round() as i32;

        // Kích thước mở rộng/thu gọn mượt cân đối hai bên (~65 ms hằng số thời gian).
        let k_size = 1.0 - (-dt / 0.065).exp();
        self.width += (target.width - self.width) * k_size;
        self.height += (target.height - self.height) * k_size;
        self.y_offset += (target.y_offset - self.y_offset) * k_size;

        // Fade-in nhanh (~150 ms đạt >96% độ rõ), fade-out êm (~420 ms).
        let tau_alpha = if target.alpha > self.alpha {
            0.045
        } else {
            0.135
        };
        let k_alpha = 1.0 - (-dt / tau_alpha).exp();
        self.alpha += (target.alpha - self.alpha) * k_alpha;

        // Khóa khớp khi đủ sát đích để dừng timer về 0% CPU.
        let mut transitioning = false;
        if (target.width - self.width).abs() < 0.6 {
            self.width = target.width;
        } else {
            transitioning = true;
        }
        if (target.height - self.height).abs() < 0.6 {
            self.height = target.height;
        } else {
            transitioning = true;
        }
        if (target.y_offset - self.y_offset).abs() < 0.4 {
            self.y_offset = target.y_offset;
        } else {
            transitioning = true;
        }
        if (target.alpha - self.alpha).abs() < 1.2 {
            self.alpha = target.alpha;
        } else {
            transitioning = true;
        }

        // Làm mượt biên độ RMS cho sóng âm Siri (attack nhanh, release êm).
        let target_rms = if speaking {
            raw_rms.clamp(0.0, 1.0)
        } else {
            0.0
        };
        let tau_rms = if target_rms > self.smoothed_rms {
            0.032
        } else {
            0.11
        };
        let k_rms = 1.0 - (-dt / tau_rms).exp();
        self.smoothed_rms += (target_rms - self.smoothed_rms) * k_rms;
        if self.smoothed_rms < 0.002 && target_rms == 0.0 {
            self.smoothed_rms = 0.0;
        }

        if target.siri_glow {
            self.siri_phase = (self.siri_phase + dt * (1.8 + self.smoothed_rms * 3.8)) % 1000.0;
        }

        let geom_changed = prev_w != self.width.round() as i32
            || prev_h != self.height.round() as i32
            || prev_a != self.alpha.round() as i32
            || prev_y != self.y_offset.round() as i32;

        (transitioning, geom_changed || target.siri_glow)
    }
}

/// Tính tọa độ `(x, y)` cho cửa sổ Dynamic Island; với `TopCenter` luôn căn giữa đối xứng.
#[must_use]
fn compute_island_origin(
    position: OverlayPosition,
    work: crate::grid::RectPx,
    w: i32,
    h: i32,
    y_offset: f32,
    dpi_scale: f32,
) -> (i32, i32) {
    let dpi = dpi_scale.max(1.0);
    let top_gap = (10.0 * dpi).round() as i32;
    let corner_margin = (16.0 * dpi).round() as i32;
    let dy = y_offset.round() as i32;
    match position {
        OverlayPosition::TopCenter => {
            let center_x = work.left + (work.right - work.left) / 2;
            (center_x - w / 2, work.top + top_gap + dy)
        }
        OverlayPosition::TopRight => (work.right - w - corner_margin, work.top + top_gap + dy),
        OverlayPosition::TopLeft => (work.left + corner_margin, work.top + top_gap + dy),
        OverlayPosition::BottomRight => (
            work.right - w - corner_margin,
            work.bottom - h - corner_margin - dy,
        ),
        OverlayPosition::BottomLeft => (
            work.left + corner_margin,
            work.bottom - h - corner_margin - dy,
        ),
    }
}

#[cfg(windows)]
pub use win_status_bar::StatusBarWindow;

#[cfg(windows)]
mod win_status_bar {
    use std::mem::size_of;
    use std::panic::catch_unwind;
    use std::time::Instant;

    use core_common::MicStatus;
    use tracing::error;
    use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        BeginPaint, BitBlt, COLOR_HIGHLIGHT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, CreatePen, CreateRoundRectRgn,
        CreateSolidBrush, DC_BRUSH, DC_PEN, DT_CENTER, DT_END_ELLIPSIS, DT_SINGLELINE, DT_VCENTER,
        DrawTextW, Ellipse, EndPaint, FONT_CHARSET, FONT_CLIP_PRECISION, FONT_OUTPUT_PRECISION,
        FONT_QUALITY, FW_BOLD, FW_NORMAL, FillRect, GetStockObject, GetSysColor, HBRUSH, HGDIOBJ,
        HRGN, InvalidateRect, LineTo, MoveToEx, PAINTSTRUCT, PS_SOLID, RoundRect, SRCCOPY,
        SelectClipRgn, SetBkMode, SetDCBrushColor, SetDCPenColor, SetTextColor, TRANSPARENT,
        UpdateWindow,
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
        IslandAnim, StatusBarState, blend_rgb, compute_island_origin, compute_island_target,
        mode_descriptor, resolve_pill_visuals, rgb_bgr, siri_gradient_rgb, waveform_bar_heights,
    };
    use crate::dpi::is_system_high_contrast;
    use crate::error::UiError;
    use crate::monitors::MonitorInfo;
    use crate::raii::{DeleteDcGuard, OwnedGdiObj, OwnedHwnd, SelectObjGuard};

    const PILL_COLOR_KEY: COLORREF = COLORREF(0x00FF_00FF);
    const TIMER_FADE_LAST_CMD: usize = 101;
    const TIMER_IDLE_HIDE: usize = 102;
    const TIMER_ANIM: usize = 103;
    const TIMER_AGENT_ACTIVE: usize = 104;
    const FADE_LAST_CMD_MS: u32 = 3_000;
    const IDLE_HIDE_DELAY_MS: u32 = 3_000;
    const ANIM_FAST_MS: u32 = 16; // ~60 fps khi đang mở rộng / fade
    const ANIM_SIRI_MS: u32 = 33; // ~30 fps khi đang thở Siri ổn định

    struct PillInner {
        state: StatusBarState,
        monitor: MonitorInfo,
        anim: IslandAnim,
        idle_expired: bool,
        visible: bool,
        anim_interval_ms: u32,
        idle_timer_armed: bool,
        last_tick: Instant,
        last_alpha: u8,
        last_x: i32,
        last_y: i32,
        last_w: i32,
        last_h: i32,
    }

    pub struct StatusBarWindow {
        hwnd: OwnedHwnd,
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
            // SAFETY: Đăng ký lớp cửa sổ Dynamic Island.
            unsafe {
                let _ = RegisterClassExW(&wc);
            }

            let ex_style = WS_EX_LAYERED
                | WS_EX_TRANSPARENT
                | WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE;

            // SAFETY: Tạo cửa sổ popup click-through, không cướp focus trên UI thread.
            let hwnd = unsafe {
                CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("Vocalis Dynamic Island"),
                    WS_POPUP,
                    0,
                    0,
                    160,
                    32,
                    None,
                    None,
                    Some(hinst.into()),
                    None,
                )
            }
            .map_err(|e| UiError::WindowCreate(e.to_string()))?;

            let dpi_scale = (monitor.dpi as f32 / 96.0).max(1.0);
            let mon_w = monitor.work_rect.right - monitor.work_rect.left;
            let init_vis = resolve_pill_visuals(&initial, is_system_high_contrast(), None);
            let init_target = compute_island_target(&initial, mon_w, dpi_scale, init_vis, false);
            let anim = IslandAnim::from_target(init_target);

            let inner = Box::new(PillInner {
                state: initial,
                monitor,
                anim,
                idle_expired: false,
                visible: true,
                anim_interval_ms: 0,
                idle_timer_armed: false,
                last_tick: Instant::now(),
                last_alpha: init_vis.alpha,
                last_x: i32::MIN,
                last_y: i32::MIN,
                last_w: 0,
                last_h: 0,
            });
            // SAFETY: Lưu state vào `GWLP_USERDATA`; giải phóng tại `WM_NCDESTROY`.
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(inner) as isize);
                let _ = SetLayeredWindowAttributes(
                    hwnd,
                    PILL_COLOR_KEY,
                    init_vis.alpha,
                    LWA_COLORKEY | LWA_ALPHA,
                );
                sync_state_and_timers(hwnd, false, true);
            }

            Ok(Self {
                hwnd: OwnedHwnd(hwnd),
            })
        }

        pub fn set_monitor(&mut self, monitor: MonitorInfo) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Cập nhật hình học màn hình trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if !ptr.is_null() {
                    (*ptr).monitor = monitor;
                }
                sync_state_and_timers(hwnd, false, true);
            }
        }

        /// Vẽ lại ngay khi Windows bật/tắt High Contrast hệ thống.
        pub fn refresh(&mut self) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Đồng bộ lại trạng thái High Contrast trên UI thread.
            unsafe {
                sync_state_and_timers(hwnd, false, true);
            }
        }

        /// Đánh thức Dynamic Island ngay lập tức (khi mở Mouse Grid / có hoạt động mới).
        pub fn wake_activity(&mut self) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Đặt lại cờ idle và fade-in ngay trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if !ptr.is_null() {
                    (*ptr).idle_expired = false;
                }
                sync_state_and_timers(hwnd, false, false);
            }
        }

        /// Cập nhật biên độ micro thực tế (RMS) & cờ đang nói (~25 Hz từ audio loop).
        pub fn set_audio_activity(&mut self, rms: f32, speaking: bool) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Cập nhật RMS/speaking trên UI thread.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if !ptr.is_null() {
                    let inner = &mut *ptr;
                    inner.state.mic_rms = rms.clamp(0.0, 1.0);
                    inner.state.speaking = speaking;
                    if speaking {
                        inner.idle_expired = false;
                    }
                }
                sync_state_and_timers(hwnd, false, false);
            }
        }

        /// Bật/tắt trạng thái nổi bật khi Agent đang gợi ý đường đi hoặc thực thi thao tác.
        pub fn set_agent_activity(&mut self, active: bool, label: Option<String>, hold_ms: u32) {
            let hwnd = self.hwnd.hwnd();
            // SAFETY: Cập nhật trạng thái nổi bật của Agent trên UI thread sở hữu `hwnd`.
            unsafe {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PillInner;
                if !ptr.is_null() {
                    let inner = &mut *ptr;
                    inner.state.agent_active = active;
                    if active {
                        inner.idle_expired = false;
                        if let Some(lbl) = label {
                            inner.state.agent_action = lbl;
                        }
                        let dur = hold_ms.clamp(300, 4_000);
                        let _ = SetTimer(Some(hwnd), TIMER_AGENT_ACTIVE, dur, None);
                    } else {
                        inner.state.agent_action.clear();
                        let _ = KillTimer(Some(hwnd), TIMER_AGENT_ACTIVE);
                    }
                }
                sync_state_and_timers(hwnd, false, false);
            }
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
                    (*ptr).idle_expired = false;
                }
                sync_state_and_timers(hwnd, reset_fade_timer, false);
            }
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn sync_state_and_timers(hwnd: HWND, reset_cmd_timer: bool, snap_immediately: bool) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PillInner;
        if ptr.is_null() {
            return;
        }
        let inner = unsafe { &mut *ptr };

        if reset_cmd_timer {
            let _ = unsafe { SetTimer(Some(hwnd), TIMER_FADE_LAST_CMD, FADE_LAST_CMD_MS, None) };
        }

        let sys_hc = is_system_high_contrast();
        let vis = resolve_pill_visuals(&inner.state, sys_hc, None);
        let dpi_scale = (inner.monitor.dpi as f32 / 96.0).max(1.0);
        let mon_w = inner.monitor.work_rect.right - inner.monitor.work_rect.left;
        let target = compute_island_target(&inner.state, mon_w, dpi_scale, vis, inner.idle_expired);

        // Nếu đang cần ẩn sau 3 s rảnh mà chưa hẹn giờ -> đặt one-shot TIMER_IDLE_HIDE (0% CPU trong lúc chờ!).
        if target.can_idle_hide && !inner.idle_expired {
            if !inner.idle_timer_armed {
                let _ = unsafe { SetTimer(Some(hwnd), TIMER_IDLE_HIDE, IDLE_HIDE_DELAY_MS, None) };
                inner.idle_timer_armed = true;
            }
        } else if inner.idle_timer_armed {
            let _ = unsafe { KillTimer(Some(hwnd), TIMER_IDLE_HIDE) };
            inner.idle_timer_armed = false;
        }

        if snap_immediately {
            inner.anim.width = target.width;
            inner.anim.height = target.height;
            inner.anim.alpha = target.alpha;
            inner.anim.y_offset = target.y_offset;
        }

        inner.last_tick = Instant::now();
        let transitioning = (target.width - inner.anim.width).abs() >= 0.6
            || (target.height - inner.anim.height).abs() >= 0.6
            || (target.alpha - inner.anim.alpha).abs() >= 1.2
            || (target.y_offset - inner.anim.y_offset).abs() >= 0.4;

        unsafe {
            apply_window_geometry_and_alpha(hwnd, inner, true);
            update_anim_timer(hwnd, inner, transitioning, target.siri_glow);
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn update_anim_timer(
        hwnd: HWND,
        inner: &mut PillInner,
        transitioning: bool,
        siri_glow: bool,
    ) {
        let desired_ms = if transitioning {
            ANIM_FAST_MS
        } else if siri_glow {
            ANIM_SIRI_MS
        } else {
            0
        };

        if desired_ms != inner.anim_interval_ms {
            if desired_ms == 0 {
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_ANIM) };
            } else {
                let _ = unsafe { SetTimer(Some(hwnd), TIMER_ANIM, desired_ms, None) };
            }
            inner.anim_interval_ms = desired_ms;
        }
    }

    /// # Safety
    /// Chỉ gọi trên UI thread sở hữu `hwnd`.
    unsafe fn apply_window_geometry_and_alpha(
        hwnd: HWND,
        inner: &mut PillInner,
        force_paint: bool,
    ) {
        let alpha = inner.anim.alpha.round().clamp(0.0, 255.0) as u8;

        // Ẩn hẳn cửa sổ khi alpha == 0 để không tốn GPU/compositor và nhường hoàn toàn không gian màn hình.
        if alpha == 0 {
            if inner.visible {
                let _ = unsafe { ShowWindow(hwnd, SW_HIDE) };
                inner.visible = false;
                inner.last_alpha = 0;
            }
            return;
        }

        let dpi_scale = (inner.monitor.dpi as f32 / 96.0).max(1.0);
        let w = inner.anim.width.round().max(32.0) as i32;
        let h = inner.anim.height.round().max(20.0) as i32;
        let (x, y) = compute_island_origin(
            inner.state.position,
            inner.monitor.work_rect,
            w,
            h,
            inner.anim.y_offset,
            dpi_scale,
        );

        let alpha_changed = alpha != inner.last_alpha;
        if alpha_changed || !inner.visible {
            let _ = unsafe {
                SetLayeredWindowAttributes(hwnd, PILL_COLOR_KEY, alpha, LWA_COLORKEY | LWA_ALPHA)
            };
            inner.last_alpha = alpha;
        }

        let pos_changed =
            x != inner.last_x || y != inner.last_y || w != inner.last_w || h != inner.last_h;
        if pos_changed || !inner.visible {
            let _ = unsafe {
                SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    x,
                    y,
                    w,
                    h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )
            };
            if !inner.visible {
                let _ = unsafe { ShowWindow(hwnd, SW_SHOWNOACTIVATE) };
                inner.visible = true;
            }
            inner.last_x = x;
            inner.last_y = y;
            inner.last_w = w;
            inner.last_h = h;
        }

        if force_paint || pos_changed {
            let _ = unsafe { InvalidateRect(Some(hwnd), None, false) };
            let _ = unsafe { UpdateWindow(hwnd) };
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
                // SAFETY: Xử lý 3 timer (fade lệnh cuối, 3 s ẩn idle, tick animation) trên UI thread.
                unsafe { handle_timer(hwnd, wparam.0) };
                LRESULT(0)
            }
            WM_PAINT => {
                // SAFETY: Vẽ Dynamic Island trong `WM_PAINT` trên UI thread.
                unsafe { paint_pill(hwnd) };
                LRESULT(0)
            }
            WM_NCDESTROY => {
                // SAFETY: Dọn timer & giải phóng `PillInner` đúng một lần khi cửa sổ bị hủy.
                unsafe {
                    let _ = KillTimer(Some(hwnd), TIMER_FADE_LAST_CMD);
                    let _ = KillTimer(Some(hwnd), TIMER_IDLE_HIDE);
                    let _ = KillTimer(Some(hwnd), TIMER_ANIM);
                    let _ = KillTimer(Some(hwnd), TIMER_AGENT_ACTIVE);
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
    /// Chỉ gọi trong `WM_TIMER` trên UI thread sở hữu `hwnd`.
    unsafe fn handle_timer(hwnd: HWND, timer_id: usize) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut PillInner;
        if ptr.is_null() {
            return;
        }
        let inner = unsafe { &mut *ptr };

        match timer_id {
            TIMER_FADE_LAST_CMD => {
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_FADE_LAST_CMD) };
                inner.state.last_command.clear();
                unsafe { sync_state_and_timers(hwnd, false, false) };
            }
            TIMER_IDLE_HIDE => {
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_IDLE_HIDE) };
                inner.idle_timer_armed = false;
                inner.idle_expired = true;
                unsafe { sync_state_and_timers(hwnd, false, false) };
            }
            TIMER_AGENT_ACTIVE => {
                let _ = unsafe { KillTimer(Some(hwnd), TIMER_AGENT_ACTIVE) };
                inner.state.agent_active = false;
                inner.state.agent_action.clear();
                unsafe { sync_state_and_timers(hwnd, false, false) };
            }
            TIMER_ANIM => {
                let now = Instant::now();
                let dt = now.duration_since(inner.last_tick).as_secs_f32();
                inner.last_tick = now;

                let sys_hc = is_system_high_contrast();
                let vis = resolve_pill_visuals(&inner.state, sys_hc, None);
                let dpi_scale = (inner.monitor.dpi as f32 / 96.0).max(1.0);
                let mon_w = inner.monitor.work_rect.right - inner.monitor.work_rect.left;
                let target =
                    compute_island_target(&inner.state, mon_w, dpi_scale, vis, inner.idle_expired);

                let (transitioning, visual_changed) =
                    inner
                        .anim
                        .step(dt, target, inner.state.mic_rms, inner.state.speaking);

                unsafe {
                    apply_window_geometry_and_alpha(hwnd, inner, visual_changed);
                    update_anim_timer(hwnd, inner, transitioning, target.siri_glow);
                }
            }
            _ => {}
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
            let w = inner.anim.width.round().max(32.0) as i32;
            let h = inner.anim.height.round().max(20.0) as i32;
            let dpi_scale = (inner.monitor.dpi as f32 / 96.0).max(1.0);
            let s = inner.state.scale.clamp(0.85, 2.2) * dpi_scale;

            let sys_hc = is_system_high_contrast();
            let sys_colors = if sys_hc {
                // SAFETY: `GetSysColor` đọc bảng màu hệ thống Windows hiện hành.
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
            let mon_w = inner.monitor.work_rect.right - inner.monitor.work_rect.left;
            let target =
                compute_island_target(&inner.state, mon_w, dpi_scale, vis, inner.idle_expired);

            if let Some(mem_dc) = DeleteDcGuard::new(unsafe { CreateCompatibleDC(Some(hdc)) })
                && let Some(bmp) =
                    OwnedGdiObj::new(HGDIOBJ(unsafe { CreateCompatibleBitmap(hdc, w, h) }.0))
            {
                let _sel_bmp = SelectObjGuard::select(mem_dc.hdc(), bmp.raw());

                // 0. Phủ nền color key trong suốt cho các góc bo tròn viên thuốc.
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

                // Chọn Stock DC_BRUSH & DC_PEN một lần duy nhất -> 0 GDI handle churn khi vẽ gradient & sóng âm!
                let dc_brush = unsafe { GetStockObject(DC_BRUSH) };
                let dc_pen = unsafe { GetStockObject(DC_PEN) };
                let _sel_br = SelectObjGuard::select(mem_dc.hdc(), dc_brush);
                let _sel_pen = SelectObjGuard::select(mem_dc.hdc(), dc_pen);

                // 1. Vẽ thân viên thuốc Dynamic Island (bo tròn hoàn toàn dạng capsule: ellipse = h).
                let pen_w = if vis.solid_high_contrast {
                    (2.0 * dpi_scale).round().max(2.0) as i32
                } else {
                    1
                };
                if pen_w > 1 {
                    if let Some(thick_pen) = OwnedGdiObj::new(HGDIOBJ(
                        unsafe { CreatePen(PS_SOLID, pen_w, COLORREF(vis.border_bgr)) }.0,
                    )) {
                        let _sp = SelectObjGuard::select(mem_dc.hdc(), thick_pen.raw());
                        unsafe {
                            SetDCBrushColor(mem_dc.hdc(), COLORREF(vis.bg_bgr));
                            let _ = RoundRect(mem_dc.hdc(), 0, 0, w, h, h, h);
                        }
                    }
                } else {
                    unsafe {
                        SetDCBrushColor(mem_dc.hdc(), COLORREF(vis.bg_bgr));
                        SetDCPenColor(mem_dc.hdc(), COLORREF(vis.border_bgr));
                        let _ = RoundRect(mem_dc.hdc(), 0, 0, w, h, h, h);
                    }
                }

                // 2. Dải sáng gradient động kiểu Siri ở đáy pill (chỉ khi đang nghe/nói & không ở High Contrast).
                if target.siri_glow && w > 40 && h > 16 {
                    let inner_r = (h - 2).max(4);
                    if let Some(clip_rgn) = OwnedGdiObj::new(HGDIOBJ(
                        unsafe { CreateRoundRectRgn(1, 1, w - 1, h - 1, inner_r, inner_r) }.0,
                    )) {
                        unsafe {
                            let _ = SelectClipRgn(mem_dc.hdc(), Some(HRGN(clip_rgn.raw().0)));
                        }
                        let voice_boost = (inner.anim.smoothed_rms * 3.5)
                            .max(if target.agent_boost { 0.85 } else { 0.0 })
                            .clamp(0.0, 1.0);
                        let core_h =
                            ((2.5 + voice_boost * 2.5) * dpi_scale).round().max(2.0) as i32;
                        let halo_h =
                            ((4.5 + voice_boost * 4.0) * dpi_scale).round().max(3.0) as i32;
                        let slices = 28_i32;
                        let phase_shift = inner.anim.siri_phase * 0.14;

                        for i in 0..slices {
                            let x0 = (w * i) / slices;
                            let x1 = ((w * (i + 1)) / slices).max(x0 + 1);
                            let t = (i as f32 / slices as f32) + phase_shift;
                            let siri_rgb = siri_gradient_rgb(t);
                            let halo_rgb =
                                blend_rgb(vis.bg_rgb, siri_rgb, 0.28 + voice_boost * 0.26);

                            let halo_rc = RECT {
                                left: x0,
                                top: (h - core_h - halo_h).max(1),
                                right: x1,
                                bottom: (h - core_h).max(1),
                            };
                            let core_rc = RECT {
                                left: x0,
                                top: (h - core_h - 1).max(1),
                                right: x1,
                                bottom: h - 1,
                            };
                            unsafe {
                                SetDCBrushColor(
                                    mem_dc.hdc(),
                                    COLORREF(rgb_bgr(halo_rgb.0, halo_rgb.1, halo_rgb.2)),
                                );
                                FillRect(mem_dc.hdc(), &halo_rc, HBRUSH(dc_brush.0));

                                SetDCBrushColor(
                                    mem_dc.hdc(),
                                    COLORREF(rgb_bgr(siri_rgb.0, siri_rgb.1, siri_rgb.2)),
                                );
                                FillRect(mem_dc.hdc(), &core_rc, HBRUSH(dc_brush.0));

                                // Khi Agent đang gợi ý đường đi / thực thi -> viền sáng Siri cả cạnh trên Dynamic Island.
                                if target.agent_boost {
                                    let top_rgb = siri_gradient_rgb(0.5 - t + phase_shift);
                                    let top_core = RECT {
                                        left: x0,
                                        top: 1,
                                        right: x1,
                                        bottom: (1 + (core_h / 2).max(2)).min(h - 1),
                                    };
                                    SetDCBrushColor(
                                        mem_dc.hdc(),
                                        COLORREF(rgb_bgr(top_rgb.0, top_rgb.1, top_rgb.2)),
                                    );
                                    FillRect(mem_dc.hdc(), &top_core, HBRUSH(dc_brush.0));
                                }
                            }
                        }

                        // Hủy vùng clip trước khi `clip_rgn` bị drop!
                        unsafe {
                            let _ = SelectClipRgn(mem_dc.hdc(), None);
                        }
                    }
                }

                // 3. Viền sáng specular 1 px cạnh trên đặc trưng kính mờ Liquid Glass (tắt ở High Contrast).
                if let Some(spec_bgr) = vis.specular_bgr {
                    let inset = (h / 2).max(10).min(w / 3);
                    if w > inset * 2 + 4 {
                        unsafe {
                            SetDCPenColor(mem_dc.hdc(), COLORREF(spec_bgr));
                            let _ = MoveToEx(mem_dc.hdc(), inset, 1, None);
                            let _ = LineTo(mem_dc.hdc(), w - inset, 1);
                        }
                    }
                }

                let is_light = inner.state.theme == super::OverlayTheme::LiquidGlassLight;
                let (icon, label, _) = mode_descriptor(inner.state.mode, is_light);
                let is_compact = target.compact || w < (210.0 * dpi_scale) as i32;

                // 4. Chấm đèn màu trạng thái bên trái.
                let pad_x = (h / 2).clamp((14.0 * dpi_scale) as i32, (24.0 * dpi_scale) as i32);
                let dot_d = if is_compact {
                    (8.0 * dpi_scale).round().max(7.0) as i32
                } else {
                    (10.0 * dpi_scale).round().max(8.0) as i32
                };
                let dot_cy = if is_compact {
                    h / 2
                } else {
                    let has_sub = !inner.state.partial.is_empty()
                        || !inner.state.last_command.is_empty()
                        || (inner.state.agent_active && !inner.state.agent_action.is_empty());
                    if has_sub {
                        (20.0 * s).round() as i32
                    } else {
                        h / 2
                    }
                };
                unsafe {
                    SetDCBrushColor(mem_dc.hdc(), COLORREF(vis.accent_bgr));
                    SetDCPenColor(mem_dc.hdc(), COLORREF(vis.accent_bgr));
                    let _ = Ellipse(
                        mem_dc.hdc(),
                        pad_x,
                        dot_cy - dot_d / 2,
                        pad_x + dot_d,
                        dot_cy + dot_d - dot_d / 2,
                    );
                }

                // 5. Sóng âm 7 cột kiểu Siri phập phồng theo biên độ micro thực tế ở cạnh phải.
                let mut right_reserved = pad_x + dot_d;
                if target.siri_glow && !is_compact {
                    let bars = waveform_bar_heights(
                        inner.anim.siri_phase,
                        inner.anim.smoothed_rms,
                        inner.state.speaking,
                    );
                    let bar_w = (3.0 * dpi_scale).round().max(2.0) as i32;
                    let bar_gap = (2.5 * dpi_scale).round().max(2.0) as i32;
                    let total_wave_w = 7 * bar_w + 6 * bar_gap;
                    let max_bar_h = ((h - (16.0 * dpi_scale) as i32) as f32)
                        .clamp(12.0 * dpi_scale, 28.0 * dpi_scale);
                    let wave_x0 = w - pad_x - total_wave_w;
                    let wave_cy = dot_cy;
                    let phase_shift = inner.anim.siri_phase * 0.14;

                    for (i, &amp) in bars.iter().enumerate() {
                        let bh = (max_bar_h * amp).round().max(4.0) as i32;
                        let bx = wave_x0 + (i as i32) * (bar_w + bar_gap);
                        let by = wave_cy - bh / 2;
                        let rgb = siri_gradient_rgb((i as f32 / 7.0) + phase_shift);
                        let col = COLORREF(rgb_bgr(rgb.0, rgb.1, rgb.2));
                        unsafe {
                            SetDCBrushColor(mem_dc.hdc(), col);
                            SetDCPenColor(mem_dc.hdc(), col);
                            let _ =
                                RoundRect(mem_dc.hdc(), bx, by, bx + bar_w, by + bh, bar_w, bar_w);
                        }
                    }
                    right_reserved = pad_x + total_wave_w + (8.0 * dpi_scale).round() as i32;
                }

                // 6. Chữ trạng thái & văn bản partial tiếng Việt căn giữa, độ tương phản cao.
                let mic_badge = match &inner.state.mic_status {
                    MicStatus::Ok { .. } => "",
                    MicStatus::Reconnecting { .. } => " [MẤT MIC]",
                    MicStatus::PrivacyBlocked => " [MIC BỊ CHẶN]",
                    MicStatus::Paused => " [TẮT MIC]",
                };

                let header = if is_compact {
                    format!("{label} · {}", inner.state.lang.as_code().to_uppercase())
                } else {
                    format!(
                        "[{icon}] {label} · {}{mic_badge}",
                        inner.state.lang.as_code().to_uppercase()
                    )
                };

                let font_main_px = if is_compact {
                    (13.0 * dpi_scale).round().max(12.0) as i32
                } else {
                    (14.5 * s).round().max(13.0) as i32
                };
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

                let left_reserved = pad_x + dot_d + (8.0 * dpi_scale).round() as i32;
                let text_inset = left_reserved.max(right_reserved);
                let text_left = text_inset.min(w / 3);
                let text_right = (w - text_inset).max(text_left + 40);

                let sub_text = if is_compact {
                    String::new()
                } else if inner.state.agent_active && !inner.state.agent_action.is_empty() {
                    format!("⚡ {}", inner.state.agent_action)
                } else if !inner.state.partial.is_empty() {
                    format!("… {}", inner.state.partial)
                } else if !inner.state.last_command.is_empty() {
                    format!("✓ {}", inner.state.last_command)
                } else {
                    String::new()
                };

                let mut hdr_rect = if sub_text.is_empty() {
                    RECT {
                        left: if is_compact { left_reserved } else { text_left },
                        top: 0,
                        right: if is_compact { w - pad_x } else { text_right },
                        bottom: h - if target.siri_glow { 3 } else { 0 },
                    }
                } else {
                    RECT {
                        left: text_left,
                        top: (5.0 * s).round() as i32,
                        right: text_right,
                        bottom: (34.0 * s).round() as i32,
                    }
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
                            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                        );
                    }
                }

                if !sub_text.is_empty() {
                    let font_sub_px = (13.5 * s).round().max(12.0) as i32;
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
                            left: pad_x + (6.0 * dpi_scale) as i32,
                            top: (33.0 * s).round() as i32,
                            right: w - pad_x - (6.0 * dpi_scale) as i32,
                            bottom: h - (8.0 * dpi_scale).round() as i32,
                        };
                        let mut wide: Vec<u16> = sub_text.encode_utf16().collect();
                        unsafe {
                            SetTextColor(mem_dc.hdc(), COLORREF(vis.sub_bgr));
                            DrawTextW(
                                mem_dc.hdc(),
                                &mut wide,
                                &mut sub_rect,
                                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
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
    fn parses_overlay_theme_and_position_defaults_to_top_center() {
        assert_eq!(
            OverlayPosition::from_str_lossy("top-center"),
            OverlayPosition::TopCenter
        );
        assert_eq!(
            OverlayPosition::from_str_lossy("unknown"),
            OverlayPosition::TopCenter
        );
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
    }

    #[test]
    fn system_high_contrast_disables_fade_out_and_siri_glow() {
        let state = StatusBarState {
            mode: ModeSummary::Sleeping,
            theme: OverlayTheme::LiquidGlassDark,
            follow_system_hc: true,
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, true, Some((0x000000, 0xFFFFFF, 0x00FFFF)));
        assert_eq!(vis.alpha, 255);
        assert!(vis.solid_high_contrast);
        assert!(vis.specular_bgr.is_none());

        // Dù đã quá 3 s idle, Windows High Contrast vẫn giữ nền đặc, không fade-out ẩn!
        let target_idle = compute_island_target(&state, 1920, 1.0, vis, true);
        assert_eq!(target_idle.alpha, 255.0);
        assert_eq!(target_idle.y_offset, 0.0);
        assert!(!target_idle.siri_glow);
        assert!(!target_idle.can_idle_hide);

        // Ngay cả khi đang nghe, High Contrast không bật gradient Siri.
        let mut listening = state;
        listening.mode = ModeSummary::Command;
        let target_listen = compute_island_target(&listening, 1920, 1.0, vis, false);
        assert!(!target_listen.siri_glow);
    }

    #[test]
    fn idle_sleep_collapses_and_fades_out_after_3s() {
        let state = StatusBarState {
            mode: ModeSummary::Sleeping,
            theme: OverlayTheme::LiquidGlassDark,
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, false, None);
        let compact = compute_island_target(&state, 1920, 1.0, vis, false);
        assert!(compact.compact);
        assert!((120.0..=160.0).contains(&compact.width));
        assert!((28.0..=32.0).contains(&compact.height));
        assert!(compact.can_idle_hide);

        let hidden = compute_island_target(&state, 1920, 1.0, vis, true);
        assert_eq!(hidden.alpha, 0.0);
        assert!(hidden.y_offset < 0.0);
    }

    #[test]
    fn expanded_island_centers_symmetrically_and_caps_width_at_60_percent() {
        let state = StatusBarState {
            mode: ModeSummary::Dictation,
            speaking: true,
            mic_rms: 0.4,
            partial: "Xin chào các bạn hôm nay chúng ta đang kiểm thử thanh trạng thái Dynamic Island mở rộng hai bên cực dài".to_string(),
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, false, None);
        let target = compute_island_target(&state, 1920, 1.0, vis, false);
        assert!(!target.compact);
        assert!(target.siri_glow);
        // Phải giới hạn <= 65% chiều rộng màn hình (mục tiêu 60% = 1152 px trên 1920).
        assert!(target.width <= 1920.0 * 0.65);
        assert!(target.width >= 1920.0 * 0.50);

        let (x, y) = compute_island_origin(
            OverlayPosition::TopCenter,
            crate::grid::RectPx {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1040,
            },
            target.width as i32,
            target.height as i32,
            0.0,
            1.0,
        );
        let left_margin = x;
        let right_margin = 1920 - (x + target.width as i32);
        assert!((left_margin - right_margin).abs() <= 1);
        assert_eq!(y, 10);
    }

    #[test]
    fn animation_fades_in_fast_and_waveform_reacts_to_rms() {
        let state = StatusBarState {
            mode: ModeSummary::Command,
            speaking: true,
            mic_rms: 0.5,
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, false, None);
        let target = compute_island_target(&state, 1920, 1.0, vis, false);

        let mut anim = IslandAnim {
            width: 144.0,
            height: 30.0,
            alpha: 0.0,
            y_offset: -14.0,
            smoothed_rms: 0.0,
            siri_phase: 0.0,
        };
        // Mô phỏng 150 ms (~10 khung 16 ms): alpha phải hiện rõ > 90% của target.
        for _ in 0..10 {
            anim.step(0.016, target, 0.5, true);
        }
        assert!(anim.alpha > target.alpha * 0.90);

        let quiet_bars = waveform_bar_heights(1.0, 0.0, false);
        let loud_bars = waveform_bar_heights(1.0, 0.5, true);
        assert!(loud_bars[3] > quiet_bars[3]);
    }

    #[test]
    fn agent_activity_wakes_island_and_respects_high_contrast() {
        let state = StatusBarState {
            mode: ModeSummary::Sleeping,
            agent_active: true,
            agent_action: "Kéo thả (2 bước)".to_string(),
            theme: OverlayTheme::LiquidGlassDark,
            ..StatusBarState::default()
        };
        let vis = resolve_pill_visuals(&state, false, None);
        let target = compute_island_target(&state, 1920, 1.0, vis, true);
        assert!(!target.compact);
        assert!(target.siri_glow);
        assert!(target.agent_boost);
        assert!(target.alpha > 200.0);

        // Khi Windows bật High Contrast: vẫn mở rộng hiển thị trạng thái Agent nhưng tắt gradient Siri.
        let vis_hc = resolve_pill_visuals(&state, true, Some((0x000000, 0xFFFFFF, 0x00FFFF)));
        let target_hc = compute_island_target(&state, 1920, 1.0, vis_hc, true);
        assert!(!target_hc.compact);
        assert!(!target_hc.siri_glow);
        assert!(target_hc.agent_boost);
        assert_eq!(target_hc.alpha, 255.0);
    }
}
