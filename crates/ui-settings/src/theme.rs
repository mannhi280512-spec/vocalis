//! Hệ thống giao diện **Liquid Glass (macOS 27 / glassmorphism)** & **Material 3 Expressive**
//! cho `vocalis-settings.exe`:
//! - Hỗ trợ: Liquid Glass Dark (mặc định), Liquid Glass Light, High Contrast (trợ năng),
//!   cùng Dark/Light Expressive.
//! - Siêu nhẹ trên Intel UHD 630: nền dải màu mềm bằng `egui::Mesh` (không dùng blur shader nặng),
//!   **Glass Card** bo góc `20 px`, màu nền alpha thấp (`rgba`), viền sáng **specular 1 px** cạnh trên/trái
//!   và đổ bóng mềm tách lớp.
//! - Sidebar, nút bấm và công tắc gạt dạng **Floating Pill** tối thiểu `44×44 px` cho Mouse Grid,
//!   nạp `C:\Windows\Fonts\segoeui.ttf` hiển thị tiếng Việt đủ dấu.

use std::f32::consts::TAU;
use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, Mesh, Pos2, Rect, RichText, Role, Sense, Shadow, Shape, Stroke, StrokeKind, Vec2,
    Visuals, WidgetInfo, pos2, vec2,
};
use tracing::{info, warn};

/// Chủ đề giao diện của cửa sổ Settings (đồng bộ với Status Bar trong `settings.toml`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    LiquidGlassDark,
    LiquidGlassLight,
    HighContrast,
    DarkExpressive,
    LightExpressive,
}

impl ThemeKind {
    pub const ALL: &'static [Self] = &[
        Self::LiquidGlassDark,
        Self::LiquidGlassLight,
        Self::HighContrast,
        Self::DarkExpressive,
        Self::LightExpressive,
    ];

    #[must_use]
    pub fn from_slug(slug: &str) -> Self {
        match slug.trim().to_ascii_lowercase().as_str() {
            "liquid-glass-light" | "liquid_glass_light" | "light" => Self::LiquidGlassLight,
            "high-contrast" | "high_contrast" | "hc" => Self::HighContrast,
            "dark-expressive" | "dark_expressive" => Self::DarkExpressive,
            "light-expressive" | "light_expressive" => Self::LightExpressive,
            _ => Self::LiquidGlassDark,
        }
    }

    #[must_use]
    pub fn slug(self) -> &'static str {
        match self {
            Self::LiquidGlassDark => "liquid-glass-dark",
            Self::LiquidGlassLight => "liquid-glass-light",
            Self::HighContrast => "high-contrast",
            Self::DarkExpressive => "dark-expressive",
            Self::LightExpressive => "light-expressive",
        }
    }

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::LiquidGlassDark => "Liquid Glass Dark (Kính mờ tối — Mặc định)",
            Self::LiquidGlassLight => "Liquid Glass Light (Kính mờ sáng)",
            Self::HighContrast => "High Contrast (Tương phản cao trợ năng)",
            Self::DarkExpressive => "Dark Expressive (Material 3 tối)",
            Self::LightExpressive => "Light Expressive (Material 3 sáng)",
        }
    }

    #[must_use]
    pub fn palette(self) -> M3Palette {
        match self {
            Self::LiquidGlassDark => M3Palette::liquid_glass_dark(),
            Self::LiquidGlassLight => M3Palette::liquid_glass_light(),
            Self::HighContrast => M3Palette::high_contrast(),
            Self::DarkExpressive => M3Palette::dark_expressive(),
            Self::LightExpressive => M3Palette::light_expressive(),
        }
    }
}

/// Bảng màu token hỗ trợ cả Liquid Glass (glassmorphism) và High Contrast / Expressive.
#[derive(Debug, Clone, Copy)]
pub struct M3Palette {
    pub canvas: Color32,
    pub rail_bg: Color32,
    pub surface_card: Color32,
    pub surface_subcard: Color32,
    pub surface_hover: Color32,
    pub outline: Color32,
    pub outline_subtle: Color32,

    pub primary: Color32,
    pub on_primary: Color32,
    pub primary_container: Color32,
    pub on_primary_container: Color32,

    pub secondary_container: Color32,
    pub on_secondary_container: Color32,

    pub tertiary_container: Color32,
    pub on_tertiary_container: Color32,

    pub error_container: Color32,
    pub on_error_container: Color32,

    pub text_primary: Color32,
    pub text_secondary: Color32,

    // Token riêng cho Liquid Glass (ambient gradient, viền specular, bóng mềm).
    pub is_glass: bool,
    pub is_light: bool,
    pub is_high_contrast: bool,
    pub ambient_corners: [Color32; 4],
    pub ambient_glows: [(Color32, [f32; 2], f32); 3],
    pub specular_top: Color32,
    pub specular_left: Color32,
    pub shadow_color: Color32,
    pub pill_shadow_color: Color32,
}

impl M3Palette {
    #[must_use]
    pub fn liquid_glass_dark() -> Self {
        Self {
            canvas: Color32::from_rgb(11, 15, 26),
            rail_bg: Color32::from_rgba_unmultiplied(22, 29, 46, 178),
            surface_card: Color32::from_rgba_unmultiplied(26, 34, 54, 166),
            surface_subcard: Color32::from_rgba_unmultiplied(36, 46, 72, 156),
            surface_hover: Color32::from_rgba_unmultiplied(88, 124, 194, 72),
            outline: Color32::from_rgba_unmultiplied(178, 206, 255, 84),
            outline_subtle: Color32::from_rgba_unmultiplied(186, 212, 255, 48),

            primary: Color32::from_rgb(128, 192, 255),
            on_primary: Color32::from_rgb(6, 24, 54),
            primary_container: Color32::from_rgba_unmultiplied(74, 142, 248, 124),
            on_primary_container: Color32::from_rgb(236, 246, 255),

            secondary_container: Color32::from_rgba_unmultiplied(54, 68, 102, 164),
            on_secondary_container: Color32::from_rgb(230, 238, 252),

            tertiary_container: Color32::from_rgba_unmultiplied(30, 118, 96, 152),
            on_tertiary_container: Color32::from_rgb(198, 250, 232),

            error_container: Color32::from_rgba_unmultiplied(148, 42, 52, 172),
            on_error_container: Color32::from_rgb(255, 224, 224),

            text_primary: Color32::from_rgb(244, 247, 255),
            text_secondary: Color32::from_rgb(186, 198, 222),

            is_glass: true,
            is_light: false,
            is_high_contrast: false,
            ambient_corners: [
                Color32::from_rgb(10, 16, 32),
                Color32::from_rgb(17, 22, 44),
                Color32::from_rgb(12, 24, 38),
                Color32::from_rgb(11, 14, 26),
            ],
            ambient_glows: [
                (
                    Color32::from_rgba_unmultiplied(64, 134, 255, 42),
                    [0.16, 0.14],
                    0.48,
                ),
                (
                    Color32::from_rgba_unmultiplied(134, 92, 246, 34),
                    [0.84, 0.24],
                    0.46,
                ),
                (
                    Color32::from_rgba_unmultiplied(36, 196, 210, 28),
                    [0.34, 0.90],
                    0.44,
                ),
            ],
            specular_top: Color32::from_rgba_unmultiplied(255, 255, 255, 118),
            specular_left: Color32::from_rgba_unmultiplied(226, 240, 255, 64),
            shadow_color: Color32::from_rgba_unmultiplied(0, 4, 14, 110),
            pill_shadow_color: Color32::from_rgba_unmultiplied(0, 6, 20, 88),
        }
    }

    #[must_use]
    pub fn liquid_glass_light() -> Self {
        Self {
            canvas: Color32::from_rgb(232, 240, 252),
            rail_bg: Color32::from_rgba_unmultiplied(255, 255, 255, 184),
            surface_card: Color32::from_rgba_unmultiplied(255, 255, 255, 174),
            surface_subcard: Color32::from_rgba_unmultiplied(244, 248, 255, 182),
            surface_hover: Color32::from_rgba_unmultiplied(62, 124, 244, 38),
            outline: Color32::from_rgba_unmultiplied(104, 134, 184, 118),
            outline_subtle: Color32::from_rgba_unmultiplied(132, 158, 204, 88),

            primary: Color32::from_rgb(18, 96, 228),
            on_primary: Color32::from_rgb(255, 255, 255),
            primary_container: Color32::from_rgba_unmultiplied(36, 116, 246, 56),
            on_primary_container: Color32::from_rgb(10, 44, 116),

            secondary_container: Color32::from_rgba_unmultiplied(224, 234, 252, 204),
            on_secondary_container: Color32::from_rgb(22, 36, 64),

            tertiary_container: Color32::from_rgba_unmultiplied(196, 244, 224, 214),
            on_tertiary_container: Color32::from_rgb(8, 76, 52),

            error_container: Color32::from_rgba_unmultiplied(255, 218, 216, 224),
            on_error_container: Color32::from_rgb(128, 20, 26),

            text_primary: Color32::from_rgb(16, 22, 36),
            text_secondary: Color32::from_rgb(64, 76, 102),

            is_glass: true,
            is_light: true,
            is_high_contrast: false,
            ambient_corners: [
                Color32::from_rgb(224, 236, 254),
                Color32::from_rgb(238, 232, 254),
                Color32::from_rgb(226, 244, 248),
                Color32::from_rgb(236, 242, 252),
            ],
            ambient_glows: [
                (
                    Color32::from_rgba_unmultiplied(116, 174, 255, 64),
                    [0.14, 0.16],
                    0.50,
                ),
                (
                    Color32::from_rgba_unmultiplied(196, 154, 255, 56),
                    [0.86, 0.22],
                    0.48,
                ),
                (
                    Color32::from_rgba_unmultiplied(112, 228, 216, 52),
                    [0.36, 0.88],
                    0.46,
                ),
            ],
            specular_top: Color32::from_rgba_unmultiplied(255, 255, 255, 240),
            specular_left: Color32::from_rgba_unmultiplied(255, 255, 255, 175),
            shadow_color: Color32::from_rgba_unmultiplied(26, 46, 86, 36),
            pill_shadow_color: Color32::from_rgba_unmultiplied(24, 48, 92, 28),
        }
    }

    #[must_use]
    pub const fn dark_expressive() -> Self {
        Self {
            canvas: Color32::from_rgb(16, 18, 25),
            rail_bg: Color32::from_rgb(20, 23, 32),
            surface_card: Color32::from_rgb(27, 31, 43),
            surface_subcard: Color32::from_rgb(34, 39, 54),
            surface_hover: Color32::from_rgb(44, 51, 70),
            outline: Color32::from_rgb(72, 80, 104),
            outline_subtle: Color32::from_rgb(48, 54, 72),

            primary: Color32::from_rgb(168, 199, 250),
            on_primary: Color32::from_rgb(7, 42, 102),
            primary_container: Color32::from_rgb(36, 59, 102),
            on_primary_container: Color32::from_rgb(218, 231, 255),

            secondary_container: Color32::from_rgb(43, 52, 72),
            on_secondary_container: Color32::from_rgb(218, 226, 245),

            tertiary_container: Color32::from_rgb(26, 71, 61),
            on_tertiary_container: Color32::from_rgb(168, 240, 217),

            error_container: Color32::from_rgb(104, 30, 34),
            on_error_container: Color32::from_rgb(255, 218, 214),

            text_primary: Color32::from_rgb(238, 241, 249),
            text_secondary: Color32::from_rgb(176, 185, 206),

            is_glass: false,
            is_light: false,
            is_high_contrast: false,
            ambient_corners: [Color32::from_rgb(16, 18, 25); 4],
            ambient_glows: [(Color32::TRANSPARENT, [0.5, 0.5], 0.0); 3],
            specular_top: Color32::TRANSPARENT,
            specular_left: Color32::TRANSPARENT,
            shadow_color: Color32::TRANSPARENT,
            pill_shadow_color: Color32::TRANSPARENT,
        }
    }

    #[must_use]
    pub const fn light_expressive() -> Self {
        Self {
            canvas: Color32::from_rgb(242, 245, 252),
            rail_bg: Color32::from_rgb(234, 239, 250),
            surface_card: Color32::from_rgb(255, 255, 255),
            surface_subcard: Color32::from_rgb(245, 248, 254),
            surface_hover: Color32::from_rgb(225, 234, 250),
            outline: Color32::from_rgb(184, 196, 220),
            outline_subtle: Color32::from_rgb(215, 223, 238),

            primary: Color32::from_rgb(27, 94, 224),
            on_primary: Color32::from_rgb(255, 255, 255),
            primary_container: Color32::from_rgb(214, 229, 255),
            on_primary_container: Color32::from_rgb(11, 44, 112),

            secondary_container: Color32::from_rgb(226, 234, 248),
            on_secondary_container: Color32::from_rgb(28, 42, 68),

            tertiary_container: Color32::from_rgb(206, 243, 227),
            on_tertiary_container: Color32::from_rgb(8, 74, 52),

            error_container: Color32::from_rgb(255, 218, 214),
            on_error_container: Color32::from_rgb(122, 20, 24),

            text_primary: Color32::from_rgb(20, 24, 36),
            text_secondary: Color32::from_rgb(76, 86, 110),

            is_glass: false,
            is_light: true,
            is_high_contrast: false,
            ambient_corners: [Color32::from_rgb(242, 245, 252); 4],
            ambient_glows: [(Color32::TRANSPARENT, [0.5, 0.5], 0.0); 3],
            specular_top: Color32::TRANSPARENT,
            specular_left: Color32::TRANSPARENT,
            shadow_color: Color32::TRANSPARENT,
            pill_shadow_color: Color32::TRANSPARENT,
        }
    }

    #[must_use]
    pub const fn high_contrast() -> Self {
        Self {
            canvas: Color32::from_rgb(0, 0, 0),
            rail_bg: Color32::from_rgb(8, 8, 8),
            surface_card: Color32::from_rgb(18, 18, 18),
            surface_subcard: Color32::from_rgb(26, 26, 26),
            surface_hover: Color32::from_rgb(44, 44, 0),
            outline: Color32::from_rgb(255, 255, 255),
            outline_subtle: Color32::from_rgb(200, 200, 200),

            primary: Color32::from_rgb(255, 224, 0),
            on_primary: Color32::from_rgb(0, 0, 0),
            primary_container: Color32::from_rgb(255, 224, 0),
            on_primary_container: Color32::from_rgb(0, 0, 0),

            secondary_container: Color32::from_rgb(28, 28, 28),
            on_secondary_container: Color32::from_rgb(255, 255, 255),

            tertiary_container: Color32::from_rgb(0, 72, 48),
            on_tertiary_container: Color32::from_rgb(255, 255, 255),

            error_container: Color32::from_rgb(140, 0, 0),
            on_error_container: Color32::from_rgb(255, 255, 255),

            text_primary: Color32::from_rgb(255, 255, 255),
            text_secondary: Color32::from_rgb(230, 230, 230),

            is_glass: false,
            is_light: false,
            is_high_contrast: true,
            ambient_corners: [Color32::BLACK; 4],
            ambient_glows: [(Color32::TRANSPARENT, [0.5, 0.5], 0.0); 3],
            specular_top: Color32::TRANSPARENT,
            specular_left: Color32::TRANSPARENT,
            shadow_color: Color32::TRANSPARENT,
            pill_shadow_color: Color32::TRANSPARENT,
        }
    }

    #[must_use]
    pub const fn card_shadow(self) -> Shadow {
        if self.is_glass {
            Shadow {
                offset: [0, 8],
                blur: 24,
                spread: 0,
                color: self.shadow_color,
            }
        } else {
            Shadow::NONE
        }
    }

    #[must_use]
    pub const fn pill_shadow(self) -> Shadow {
        if self.is_glass {
            Shadow {
                offset: [0, 4],
                blur: 14,
                spread: 0,
                color: self.pill_shadow_color,
            }
        } else {
            Shadow::NONE
        }
    }
}

/// Nạp font hệ thống `Segoe UI` từ `C:\Windows\Fonts` vào đầu danh sách Proportional
/// để tiếng Việt có dấu hiển thị sắc nét ở mọi mức phóng đại 100–250%.
pub fn install_vietnamese_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    let candidates = [
        r"C:\Windows\Fonts\segoeui.ttf",
        r"C:\Windows\Fonts\arial.ttf",
        r"C:\Windows\Fonts\tahoma.ttf",
    ];
    let mut loaded = false;
    for path in candidates {
        if Path::new(path).exists()
            && let Ok(bytes) = std::fs::read(path)
        {
            fonts.font_data.insert(
                "vocalis_ui".to_owned(),
                Arc::new(FontData::from_owned(bytes)),
            );
            fonts
                .families
                .entry(FontFamily::Proportional)
                .or_default()
                .insert(0, "vocalis_ui".to_owned());
            info!(font = path, "Loaded Windows UI font for Vietnamese support");
            loaded = true;
            break;
        }
    }
    if !loaded {
        warn!("Could not load Segoe UI/Arial from C:\\Windows\\Fonts; using egui default fonts");
    }
    // Nạp thêm Segoe UI Symbol làm font dự phòng cho các ký hiệu (●, ○, →, …) nếu có trên Windows.
    let sym_path = r"C:\Windows\Fonts\seguisym.ttf";
    if Path::new(sym_path).exists()
        && let Ok(bytes) = std::fs::read(sym_path)
    {
        fonts.font_data.insert(
            "vocalis_sym".to_owned(),
            Arc::new(FontData::from_owned(bytes)),
        );
        let prop = fonts.families.entry(FontFamily::Proportional).or_default();
        let insert_idx = usize::from(loaded);
        prop.insert(insert_idx, "vocalis_sym".to_owned());
    }
    ctx.set_fonts(fonts);
}

/// Áp dụng bảng màu Liquid Glass / Expressive / High Contrast, phóng đại 100–250% và vùng bấm `>= 44×44 px`.
pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind, ui_scale: f32) {
    let scale = ui_scale.clamp(1.0, 2.5);
    ctx.set_zoom_factor(scale);

    let p = kind.palette();
    let visuals = build_visuals(p);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        // Giữ chuẩn trợ năng tối thiểu 44×44 px cho Mouse Grid & người khuyết tật tay.
        style.spacing.interact_size = Vec2::new(44.0, 44.0);
        style.spacing.button_padding = Vec2::new(18.0, 11.0);
        style.spacing.item_spacing = Vec2::new(12.0, 12.0);
        style.spacing.slider_width = 240.0;
        style.spacing.combo_width = 320.0;
        style.spacing.window_margin = Margin::same(16);
    });
}

fn build_visuals(p: M3Palette) -> Visuals {
    let mut v = if p.is_light {
        Visuals::light()
    } else {
        Visuals::dark()
    };
    let border_w = if p.is_high_contrast { 2.0 } else { 1.0 };

    v.panel_fill = if p.is_glass {
        Color32::TRANSPARENT
    } else {
        p.canvas
    };
    v.window_fill = p.surface_card;
    v.faint_bg_color = p.surface_subcard;
    v.extreme_bg_color = p.surface_subcard;
    v.override_text_color = Some(p.text_primary);
    v.hyperlink_color = p.primary;
    v.warn_fg_color = if p.is_high_contrast {
        p.primary
    } else if p.is_light {
        Color32::from_rgb(176, 108, 0)
    } else {
        Color32::from_rgb(248, 196, 82)
    };
    v.error_fg_color = p.on_error_container;

    v.window_corner_radius = CornerRadius::same(20);
    v.window_stroke = Stroke::new(border_w, p.outline);
    v.window_shadow = p.card_shadow();
    v.popup_shadow = p.pill_shadow();
    v.selection.bg_fill = p.primary_container;
    v.selection.stroke = Stroke::new(1.5, p.primary);

    // Non-interactive
    v.widgets.noninteractive.bg_fill = p.surface_card;
    v.widgets.noninteractive.weak_bg_fill = p.surface_subcard;
    v.widgets.noninteractive.bg_stroke = Stroke::new(border_w, p.outline_subtle);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.5, p.text_primary);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(16);

    // Inactive controls (floating pill inputs / dropdowns / buttons)
    v.widgets.inactive.bg_fill = p.surface_subcard;
    v.widgets.inactive.weak_bg_fill = p.secondary_container;
    v.widgets.inactive.bg_stroke = Stroke::new(border_w, p.outline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.5, p.text_primary);
    v.widgets.inactive.corner_radius = CornerRadius::same(22);

    // Hovered
    v.widgets.hovered.bg_fill = p.surface_hover;
    v.widgets.hovered.weak_bg_fill = p.surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, p.primary);
    v.widgets.hovered.fg_stroke = Stroke::new(1.8, p.text_primary);
    v.widgets.hovered.corner_radius = CornerRadius::same(22);

    // Active / Pressed
    v.widgets.active.bg_fill = p.primary;
    v.widgets.active.weak_bg_fill = p.primary_container;
    v.widgets.active.bg_stroke = Stroke::new(1.8, p.primary);
    v.widgets.active.fg_stroke = Stroke::new(2.0, p.on_primary);
    v.widgets.active.corner_radius = CornerRadius::same(22);

    // Open combo
    v.widgets.open.bg_fill = p.primary_container;
    v.widgets.open.weak_bg_fill = p.primary_container;
    v.widgets.open.bg_stroke = Stroke::new(1.5, p.primary);
    v.widgets.open.fg_stroke = Stroke::new(1.8, p.on_primary_container);
    v.widgets.open.corner_radius = CornerRadius::same(22);

    v
}

// ============================================================================
// Liquid Glass Ambient Backdrop & Specular Highlight Helpers (UHD 630 Friendly)
// ============================================================================

/// Vẽ nền dải màu mềm (ambient subtle gradient) bằng mesh tam giác siêu nhẹ (~60 tam giác,
/// không dùng shader mờ nặng) để các thẻ Glass Card phía trên tạo hiệu ứng kính mờ chân thực.
pub fn paint_ambient_backdrop(ctx: &egui::Context, rect: Rect, p: M3Palette) {
    let painter = ctx.layer_painter(egui::LayerId::background());
    if !p.is_glass {
        painter.rect_filled(rect, CornerRadius::ZERO, p.canvas);
        return;
    }

    // 1. Nền 4 góc gradient mềm (2 tam giác)
    let mut base = Mesh::default();
    base.colored_vertex(rect.left_top(), p.ambient_corners[0]);
    base.colored_vertex(rect.right_top(), p.ambient_corners[1]);
    base.colored_vertex(rect.right_bottom(), p.ambient_corners[2]);
    base.colored_vertex(rect.left_bottom(), p.ambient_corners[3]);
    base.add_triangle(0, 1, 2);
    base.add_triangle(0, 2, 3);
    painter.add(Shape::mesh(base));

    // 2. Ba quầng sáng ambient mềm (radial triangle fan mờ dần ra trong suốt)
    let max_dim = rect.width().max(rect.height()).max(1.0);
    for (center_color, rel, radius_frac) in p.ambient_glows {
        if center_color.a() == 0 || radius_frac <= 0.0 {
            continue;
        }
        let center = pos2(
            rect.left() + rect.width() * rel[0],
            rect.top() + rect.height() * rel[1],
        );
        let radius = max_dim * radius_frac;
        let segments: u32 = 20;
        let mut fan = Mesh::default();
        fan.colored_vertex(center, center_color);
        for i in 0..segments {
            let angle = (i as f32 / segments as f32) * TAU;
            let pt = pos2(
                center.x + angle.cos() * radius,
                center.y + angle.sin() * radius,
            );
            fan.colored_vertex(pt, Color32::TRANSPARENT);
        }
        for i in 0..segments {
            let next = if i + 1 == segments { 1 } else { i + 2 };
            fan.add_triangle(0, i + 1, next);
        }
        painter.add(Shape::mesh(fan));
    }
}

/// Vẽ viền sáng specular `1 px` cạnh trên và cạnh trái (đặc trưng Liquid Glass macOS 27).
pub fn paint_glass_specular(painter: &egui::Painter, rect: Rect, radius: f32, p: M3Palette) {
    if !p.is_glass {
        return;
    }
    let inset_x = radius.min(rect.width() * 0.45);
    let inset_y = radius.min(rect.height() * 0.45);
    // Cạnh trên sáng rõ nhất (ánh sáng chiếu từ trên xuống)
    if rect.width() > inset_x * 2.0 + 4.0 {
        painter.line_segment(
            [
                pos2(rect.left() + inset_x, rect.top() + 0.75),
                pos2(rect.right() - inset_x, rect.top() + 0.75),
            ],
            Stroke::new(1.0, p.specular_top),
        );
    }
    // Cạnh trái sáng dịu tạo chiều sâu khối kính
    if rect.height() > inset_y * 2.0 + 4.0 {
        painter.line_segment(
            [
                pos2(rect.left() + 0.75, rect.top() + inset_y),
                pos2(rect.left() + 0.75, rect.bottom() - inset_y),
            ],
            Stroke::new(1.0, p.specular_left),
        );
    }
}

// ============================================================================
// Reusable Liquid Glass / Material 3 Components (Zero External Crates)
// ============================================================================

/// Tiêu đề đầu trang thoáng, rõ ràng (chữ lớn đậm + mô tả phụ dịu mắt).
pub fn m3_page_header(ui: &mut egui::Ui, p: M3Palette, title: &str, subtitle: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(title)
            .size(25.0)
            .strong()
            .color(p.text_primary),
    );
    if !subtitle.is_empty() {
        ui.add_space(2.0);
        ui.label(RichText::new(subtitle).size(13.5).color(p.text_secondary));
    }
    ui.add_space(14.0);
}

/// Thẻ nhóm tùy chọn (**Glass Card** bo góc `20 px`, nền alpha thấp, bóng mềm & viền sáng specular `1 px`).
pub fn m3_card(
    ui: &mut egui::Ui,
    p: M3Palette,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let border_w = if p.is_high_contrast { 2.0 } else { 1.0 };
    let radius: u8 = if p.is_glass { 20 } else { 18 };
    let inner = Frame::new()
        .fill(p.surface_card)
        .stroke(Stroke::new(border_w, p.outline_subtle))
        .corner_radius(CornerRadius::same(radius))
        .shadow(p.card_shadow())
        .inner_margin(Margin::symmetric(20, 16))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            if !title.is_empty() {
                ui.label(RichText::new(title).size(16.0).strong().color(p.primary));
            }
            if let Some(sub) = subtitle
                && !sub.is_empty()
            {
                ui.label(RichText::new(sub).size(13.0).color(p.text_secondary));
            }
            if !title.is_empty() || subtitle.is_some() {
                ui.add_space(8.0);
            }
            add_contents(ui);
        });
    paint_glass_specular(ui.painter(), inner.response.rect, f32::from(radius), p);
    ui.add_space(14.0);
}

/// Thẻ con (Glass Subcard) nằm bên trong một Glass Card (từng mục lệnh / model / quy tắc).
pub fn m3_subcard(ui: &mut egui::Ui, p: M3Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    let border_w = if p.is_high_contrast { 1.5 } else { 1.0 };
    let radius: u8 = if p.is_glass { 16 } else { 14 };
    let inner = Frame::new()
        .fill(p.surface_subcard)
        .stroke(Stroke::new(border_w, p.outline_subtle))
        .corner_radius(CornerRadius::same(radius))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
    paint_glass_specular(ui.painter(), inner.response.rect, f32::from(radius), p);
    ui.add_space(8.0);
}

/// Công tắc gạt **Floating Pill Switch** (cao tối thiểu `48 px`, track kính mờ `58×34 px`,
/// đầu gạt nổi có viền specular & dấu tích đa giác quan, gắn AccessKit `Role::CheckBox`).
pub fn m3_switch(
    ui: &mut egui::Ui,
    p: M3Palette,
    value: &mut bool,
    label: &str,
    subtitle: Option<&str>,
) -> egui::Response {
    let desired_w = ui.available_width().max(260.0);
    let desired_h = if subtitle.is_some() { 58.0 } else { 48.0 };
    let (rect, mut response) = ui.allocate_exact_size(vec2(desired_w, desired_h), Sense::click());

    if response.clicked() {
        *value = !*value;
        response.mark_changed();
    }

    response.widget_info(|| WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *value, label));

    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(response.id, *value);
        let painter = ui.painter();

        // Nền hover mềm dạng pill cho toàn hàng để dễ chọn bằng chuột / Mouse Grid
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, CornerRadius::same(16), p.surface_hover);
            if p.is_high_contrast || response.has_focus() {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(16),
                    Stroke::new(2.0, p.primary),
                    StrokeKind::Inside,
                );
            } else if p.is_glass {
                paint_glass_specular(painter, rect, 16.0, p);
            }
        }

        // Track Floating Pill (58×34 px) đặt bên phải hàng
        let track_size = vec2(58.0, 34.0);
        let track_rect = Rect::from_center_size(
            pos2(rect.right() - 10.0 - track_size.x * 0.5, rect.center().y),
            track_size,
        );
        let track_radius = CornerRadius::same(17);

        let track_fill = if *value { p.primary } else { p.surface_subcard };
        let track_stroke = if *value {
            Stroke::new(
                if p.is_high_contrast { 2.0 } else { 1.0 },
                if p.is_glass {
                    p.specular_top
                } else {
                    p.on_primary
                },
            )
        } else {
            Stroke::new(if p.is_high_contrast { 2.0 } else { 1.2 }, p.outline)
        };
        painter.rect(
            track_rect,
            track_radius,
            track_fill,
            track_stroke,
            StrokeKind::Inside,
        );

        // Đầu gạt tròn nổi (26 px khi bật, 20 px khi tắt) kèm bóng nhỏ trong Liquid Glass
        let thumb_r = egui::lerp(10.0..=13.0, how_on);
        let cx = egui::lerp(
            (track_rect.left() + 17.0)..=(track_rect.right() - 17.0),
            how_on,
        );
        let cy = track_rect.center().y;
        if p.is_glass {
            painter.circle_filled(pos2(cx, cy + 1.5), thumb_r, p.pill_shadow_color);
        }
        let thumb_color = if *value {
            p.on_primary
        } else if p.is_high_contrast || (p.is_glass && p.is_light) {
            Color32::WHITE
        } else {
            p.text_secondary
        };
        painter.circle_filled(pos2(cx, cy), thumb_r, thumb_color);
        if p.is_glass {
            painter.circle_stroke(pos2(cx, cy), thumb_r, Stroke::new(1.0, p.specular_top));
        }

        // Dấu tích đa giác quan khi bật (không truyền đạt chỉ bằng màu)
        if *value {
            painter.line_segment(
                [pos2(cx - 4.0, cy), pos2(cx - 1.0, cy + 3.5)],
                Stroke::new(2.2, p.primary),
            );
            painter.line_segment(
                [pos2(cx - 1.0, cy + 3.5), pos2(cx + 4.5, cy - 3.5)],
                Stroke::new(2.2, p.primary),
            );
        }

        // Nhãn chữ bên trái (chừa vùng an toàn cho switch bên phải)
        let text_left = rect.left() + 12.0;
        let text_max_w = (track_rect.left() - text_left - 14.0).max(80.0);
        if let Some(sub) = subtitle {
            let title_galley = painter.layout(
                label.to_string(),
                FontId::proportional(14.5),
                p.text_primary,
                text_max_w,
            );
            let sub_galley = painter.layout(
                sub.to_string(),
                FontId::proportional(12.0),
                p.text_secondary,
                text_max_w,
            );
            let total_h = title_galley.size().y + 2.0 + sub_galley.size().y;
            let top_y = rect.center().y - total_h * 0.5;
            painter.galley(pos2(text_left, top_y), title_galley, p.text_primary);
            painter.galley(pos2(text_left, top_y + 20.0), sub_galley, p.text_secondary);
        } else {
            let galley = painter.layout(
                label.to_string(),
                FontId::proportional(14.5),
                p.text_primary,
                text_max_w,
            );
            let pos = pos2(text_left, rect.center().y - galley.size().y * 0.5);
            painter.galley(pos, galley, p.text_primary);
        }
    }

    response
}

/// Nút bấm chính **Floating Pill** (cao tối thiểu `44 px`, bo tròn hoàn toàn + viền specular kính).
pub fn m3_primary_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_primary))
        .fill(p.primary)
        .stroke(Stroke::new(
            if p.is_high_contrast {
                2.0
            } else if p.is_glass {
                1.0
            } else {
                0.0
            },
            if p.is_glass {
                p.specular_top
            } else {
                p.outline
            },
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(108.0, 44.0));
    let resp = ui.add(btn);
    paint_glass_specular(ui.painter(), resp.rect, 22.0, p);
    resp
}

/// Nút bấm phụ **Floating Pill** (Tonal Glass Pill Button, cao tối thiểu `44 px`).
pub fn m3_tonal_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_secondary_container))
        .fill(p.secondary_container)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.0 },
            if p.is_glass {
                p.outline
            } else {
                p.outline_subtle
            },
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(88.0, 44.0));
    let resp = ui.add(btn);
    paint_glass_specular(ui.painter(), resp.rect, 22.0, p);
    resp
}

/// Nút bấm viền **Floating Pill** (Outlined Glass Pill Button, cao tối thiểu `44 px`).
pub fn m3_outlined_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let fill = if p.is_glass {
        Color32::from_rgba_unmultiplied(
            p.surface_subcard.r(),
            p.surface_subcard.g(),
            p.surface_subcard.b(),
            92,
        )
    } else {
        Color32::TRANSPARENT
    };
    let btn = egui::Button::new(RichText::new(text).color(p.text_primary))
        .fill(fill)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.0 },
            p.outline,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(88.0, 44.0));
    let resp = ui.add(btn);
    paint_glass_specular(ui.painter(), resp.rect, 22.0, p);
    resp
}

/// Nút bấm cảnh báo / xóa **Floating Pill** (Error Tonal Pill Button, cao tối thiểu `44 px`).
pub fn m3_danger_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_error_container))
        .fill(p.error_container)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.0 },
            p.on_error_container,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(84.0, 44.0));
    let resp = ui.add(btn);
    paint_glass_specular(ui.painter(), resp.rect, 22.0, p);
    resp
}

/// Biểu tượng vector sắc nét cho Navigation Rail (không phụ thuộc glyph font hệ thống).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NavIcon {
    General,
    Audio,
    Language,
    Commands,
    Models,
    Accessibility,
    About,
}

fn draw_nav_icon(painter: &egui::Painter, center: Pos2, icon: NavIcon, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    let thin = Stroke::new(1.4, color);
    match icon {
        NavIcon::General => {
            painter.line_segment(
                [
                    pos2(center.x - 7.5, center.y - 4.0),
                    pos2(center.x + 7.5, center.y - 4.0),
                ],
                thin,
            );
            painter.circle_filled(pos2(center.x - 2.5, center.y - 4.0), 2.6, color);
            painter.line_segment(
                [
                    pos2(center.x - 7.5, center.y + 4.0),
                    pos2(center.x + 7.5, center.y + 4.0),
                ],
                thin,
            );
            painter.circle_filled(pos2(center.x + 3.0, center.y + 4.0), 2.6, color);
        }
        NavIcon::Audio => {
            let capsule = Rect::from_center_size(pos2(center.x, center.y - 2.5), vec2(6.5, 9.5));
            painter.rect_stroke(capsule, CornerRadius::same(4), stroke, StrokeKind::Middle);
            painter.line_segment(
                [
                    pos2(center.x - 5.5, center.y + 1.5),
                    pos2(center.x + 5.5, center.y + 1.5),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(center.x, center.y + 2.5),
                    pos2(center.x, center.y + 6.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(center.x - 3.5, center.y + 6.5),
                    pos2(center.x + 3.5, center.y + 6.5),
                ],
                stroke,
            );
        }
        NavIcon::Language => {
            painter.circle_stroke(center, 7.2, stroke);
            painter.line_segment(
                [
                    pos2(center.x - 7.0, center.y),
                    pos2(center.x + 7.0, center.y),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(center.x, center.y - 7.0),
                    pos2(center.x, center.y + 7.0),
                ],
                thin,
            );
        }
        NavIcon::Commands => {
            let box_rect = Rect::from_center_size(center, vec2(15.0, 12.5));
            painter.rect_stroke(box_rect, CornerRadius::same(3), stroke, StrokeKind::Middle);
            painter.line_segment(
                [
                    pos2(center.x - 4.0, center.y - 2.5),
                    pos2(center.x - 1.0, center.y),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(center.x - 1.0, center.y),
                    pos2(center.x - 4.0, center.y + 2.5),
                ],
                stroke,
            );
            painter.line_segment(
                [
                    pos2(center.x + 0.5, center.y + 2.5),
                    pos2(center.x + 4.5, center.y + 2.5),
                ],
                stroke,
            );
        }
        NavIcon::Models => {
            let pts = [
                pos2(center.x, center.y - 6.5),
                pos2(center.x + 7.0, center.y - 2.0),
                pos2(center.x, center.y + 2.5),
                pos2(center.x - 7.0, center.y - 2.0),
                pos2(center.x, center.y - 6.5),
            ];
            for w in pts.windows(2) {
                painter.line_segment([w[0], w[1]], stroke);
            }
            painter.line_segment(
                [
                    pos2(center.x - 6.0, center.y + 3.0),
                    pos2(center.x, center.y + 6.8),
                ],
                thin,
            );
            painter.line_segment(
                [
                    pos2(center.x, center.y + 6.8),
                    pos2(center.x + 6.0, center.y + 3.0),
                ],
                thin,
            );
        }
        NavIcon::Accessibility => {
            painter.circle_stroke(center, 7.2, stroke);
            painter.circle_filled(center, 2.3, color);
        }
        NavIcon::About => {
            painter.circle_stroke(center, 7.2, stroke);
            painter.circle_filled(pos2(center.x, center.y - 3.2), 1.3, color);
            painter.line_segment(
                [
                    pos2(center.x, center.y - 0.5),
                    pos2(center.x, center.y + 4.2),
                ],
                stroke,
            );
        }
    }
}

/// Mục điều hướng bên trái dạng **Floating Pill** (`50 px` cao, viền sáng specular khi đang chọn).
pub fn m3_nav_item(
    ui: &mut egui::Ui,
    p: M3Palette,
    icon: NavIcon,
    label: &str,
    selected: bool,
) -> egui::Response {
    let desired = vec2(ui.available_width(), 50.0);
    let (rect, response) = ui.allocate_exact_size(desired, Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, selected, label));

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let pill_radius = CornerRadius::same(25);
        if selected {
            painter.rect_filled(rect, pill_radius, p.primary_container);
            if p.is_high_contrast {
                painter.rect_stroke(
                    rect,
                    pill_radius,
                    Stroke::new(2.0, Color32::WHITE),
                    StrokeKind::Inside,
                );
            } else if p.is_glass {
                painter.rect_stroke(
                    rect,
                    pill_radius,
                    Stroke::new(1.0, p.outline),
                    StrokeKind::Inside,
                );
                paint_glass_specular(painter, rect, 24.0, p);
            }
        } else if response.hovered() {
            painter.rect_filled(rect, pill_radius, p.surface_hover);
            if p.is_glass {
                paint_glass_specular(painter, rect, 24.0, p);
            }
        }

        let fg = if selected {
            p.on_primary_container
        } else {
            p.text_primary
        };

        // Vạch nhấn bên trái khi đang chọn (tăng nhận diện đa giác quan)
        if selected {
            let bar =
                Rect::from_center_size(pos2(rect.left() + 10.0, rect.center().y), vec2(4.0, 20.0));
            painter.rect_filled(bar, CornerRadius::same(2), p.on_primary_container);
        }

        draw_nav_icon(painter, pos2(rect.left() + 31.0, rect.center().y), icon, fg);
        painter.text(
            pos2(rect.left() + 52.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            FontId::proportional(if selected { 15.0 } else { 14.5 }),
            fg,
        );
    }

    response
}

/// Kiểu màu nhấn cho Chip / Badge.
#[derive(Debug, Clone, Copy)]
pub enum ChipTone {
    Primary,
    Success,
    Neutral,
    Danger,
}

/// Nhãn trạng thái dạng **Floating Pill Chip** (viền specular 1 px trong chế độ Liquid Glass).
pub fn m3_chip(ui: &mut egui::Ui, p: M3Palette, text: &str, tone: ChipTone) {
    let (bg, fg) = match tone {
        ChipTone::Primary => (p.primary_container, p.on_primary_container),
        ChipTone::Success => (p.tertiary_container, p.on_tertiary_container),
        ChipTone::Neutral => (p.secondary_container, p.on_secondary_container),
        ChipTone::Danger => (p.error_container, p.on_error_container),
    };
    let stroke = if p.is_high_contrast {
        Stroke::new(1.5, fg)
    } else if p.is_glass {
        Stroke::new(1.0, p.outline_subtle)
    } else {
        Stroke::NONE
    };
    let inner = Frame::new()
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(15))
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).strong().color(fg));
        });
    paint_glass_specular(ui.painter(), inner.response.rect, 15.0, p);
}

/// Thanh tiến trình dạng **Floating Pill** (bo tròn hoàn toàn, viền specular 1 px).
pub fn m3_progress_bar(ui: &mut egui::Ui, p: M3Palette, fraction: f32, text: &str) {
    let frac = fraction.clamp(0.0, 1.0);
    let desired = vec2(ui.available_width().max(200.0), 36.0);
    let (rect, _resp) = ui.allocate_exact_size(desired, Sense::hover());

    if ui.is_rect_visible(rect) {
        let painter = ui.painter();
        let radius = CornerRadius::same(18);
        painter.rect(
            rect,
            radius,
            p.surface_subcard,
            Stroke::new(if p.is_high_contrast { 2.0 } else { 1.0 }, p.outline),
            StrokeKind::Inside,
        );
        if frac > 0.0 {
            let fill_w = (rect.width() * frac).max(16.0).min(rect.width());
            let fill_rect = Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
            painter.rect_filled(fill_rect, radius, p.primary_container);
        }
        paint_glass_specular(painter, rect, 18.0, p);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.5),
            p.text_primary,
        );
    }
}
