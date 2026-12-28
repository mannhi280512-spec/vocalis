//! Theme trợ năng cho Settings UI: High Contrast mặc định, Dark, Light,
//! cỡ control tối thiểu 44×44 px và nạp font Segoe UI để hiển thị tiếng Việt đầy đủ dấu.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, Stroke, Vec2, Visuals,
};
use tracing::{info, warn};

/// Chủ đề giao diện của cửa sổ Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    HighContrast,
    Dark,
    Light,
}

impl ThemeKind {
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::HighContrast => "Tương phản cao (Mặc định)",
            Self::Dark => "Tối (Dark)",
            Self::Light => "Sáng (Light)",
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
    ctx.set_fonts(fonts);
}

/// Áp dụng theme, độ phóng chữ (1.0..=2.5) và kích thước vùng bấm tối thiểu 44×44 px.
pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind, ui_scale: f32) {
    let scale = ui_scale.clamp(1.0, 2.5);
    ctx.set_zoom_factor(scale);

    let visuals = match kind {
        ThemeKind::HighContrast => high_contrast_visuals(),
        ThemeKind::Dark => Visuals::dark(),
        ThemeKind::Light => Visuals::light(),
    };
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        // Mục 4 (Phase 4): phần tử tương tác lớn tối thiểu 44×44 px cho người dùng Mouse Grid / tay yếu.
        style.spacing.interact_size = Vec2::new(44.0, 44.0);
        style.spacing.button_padding = Vec2::new(14.0, 10.0);
        style.spacing.item_spacing = Vec2::new(10.0, 10.0);
        style.spacing.slider_width = 220.0;
        style.spacing.combo_width = 260.0;
    });
}

fn high_contrast_visuals() -> Visuals {
    let mut v = Visuals::dark();
    let black = Color32::from_rgb(0, 0, 0);
    let surface = Color32::from_rgb(16, 16, 16);
    let surface_hover = Color32::from_rgb(36, 36, 0);
    let white = Color32::from_rgb(255, 255, 255);
    let yellow = Color32::from_rgb(255, 224, 0);
    let cyan = Color32::from_rgb(0, 235, 255);

    v.panel_fill = black;
    v.window_fill = black;
    v.faint_bg_color = surface;
    v.extreme_bg_color = Color32::from_rgb(10, 10, 10);
    v.override_text_color = Some(white);
    v.hyperlink_color = cyan;
    v.warn_fg_color = yellow;
    v.error_fg_color = Color32::from_rgb(255, 96, 96);

    v.window_stroke = Stroke::new(2.0, white);
    v.selection.bg_fill = yellow;
    v.selection.stroke = Stroke::new(2.0, black);

    v.widgets.noninteractive.bg_fill = black;
    v.widgets.noninteractive.weak_bg_fill = surface;
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.5, Color32::from_rgb(180, 180, 180));
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.5, white);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(4);

    v.widgets.inactive.bg_fill = surface;
    v.widgets.inactive.weak_bg_fill = surface;
    v.widgets.inactive.bg_stroke = Stroke::new(2.0, white);
    v.widgets.inactive.fg_stroke = Stroke::new(2.0, white);
    v.widgets.inactive.corner_radius = CornerRadius::same(4);

    v.widgets.hovered.bg_fill = surface_hover;
    v.widgets.hovered.weak_bg_fill = surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(2.5, yellow);
    v.widgets.hovered.fg_stroke = Stroke::new(2.0, yellow);
    v.widgets.hovered.corner_radius = CornerRadius::same(4);

    v.widgets.active.bg_fill = yellow;
    v.widgets.active.weak_bg_fill = yellow;
    v.widgets.active.bg_stroke = Stroke::new(2.5, white);
    v.widgets.active.fg_stroke = Stroke::new(2.0, black);
    v.widgets.active.corner_radius = CornerRadius::same(4);

    v.widgets.open.bg_fill = surface_hover;
    v.widgets.open.weak_bg_fill = surface_hover;
    v.widgets.open.bg_stroke = Stroke::new(2.0, yellow);
    v.widgets.open.fg_stroke = Stroke::new(2.0, yellow);

    v
}
