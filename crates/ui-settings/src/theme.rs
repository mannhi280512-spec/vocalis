//! Hệ thống thiết kế Android 17 / Material 3 Expressive cho `vocalis-settings.exe`:
//! - Hỗ trợ 3 bảng màu: Dark Expressive (mặc định), Light Expressive, và High Contrast (trợ năng thị lực kém).
//! - Nạp font `C:\Windows\Fonts\segoeui.ttf` hiển thị tiếng Việt đủ dấu ở mọi mức phóng đại 100–250%.
//! - Bộ widget thuần `egui` (không thêm thư viện nặng): Grouped Card bo góc 18 px,
//!   Material 3 Switch có đầu gạt lớn, Pill Button (`>= 44×44 px`), Navigation Rail pill, Chip badge.

use std::path::Path;
use std::sync::Arc;

use eframe::egui::{
    self, Align2, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame,
    Margin, RichText, Role, Sense, Stroke, StrokeKind, Vec2, Visuals, WidgetInfo, pos2, vec2,
};
use tracing::{info, warn};

/// Chủ đề giao diện của cửa sổ Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ThemeKind {
    DarkExpressive,
    LightExpressive,
    HighContrast,
}

impl ThemeKind {
    pub const ALL: &'static [Self] = &[
        Self::DarkExpressive,
        Self::LightExpressive,
        Self::HighContrast,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::DarkExpressive => "Dark Expressive (Mặc định)",
            Self::LightExpressive => "Light Expressive (Sáng hiện đại)",
            Self::HighContrast => "High Contrast (Tương phản cao trợ năng)",
        }
    }

    #[must_use]
    pub fn palette(self) -> M3Palette {
        match self {
            Self::DarkExpressive => M3Palette::dark_expressive(),
            Self::LightExpressive => M3Palette::light_expressive(),
            Self::HighContrast => M3Palette::high_contrast(),
        }
    }
}

/// Bảng màu token Material 3 Expressive.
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
    pub is_high_contrast: bool,
}

impl M3Palette {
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
            is_high_contrast: false,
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
            is_high_contrast: false,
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
            is_high_contrast: true,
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

/// Áp dụng bảng màu Material 3 Expressive, phóng đại 100–250% và vùng bấm tối thiểu 44×44 px.
pub fn apply_theme(ctx: &egui::Context, kind: ThemeKind, ui_scale: f32) {
    let scale = ui_scale.clamp(1.0, 2.5);
    ctx.set_zoom_factor(scale);

    let p = kind.palette();
    let visuals = build_visuals(kind, p);
    ctx.set_visuals(visuals);

    ctx.all_styles_mut(|style| {
        // Giữ chuẩn trợ năng tối thiểu 44×44 px cho Mouse Grid & người khuyết tật tay.
        style.spacing.interact_size = Vec2::new(44.0, 44.0);
        style.spacing.button_padding = Vec2::new(18.0, 11.0);
        style.spacing.item_spacing = Vec2::new(12.0, 12.0);
        style.spacing.slider_width = 240.0;
        style.spacing.combo_width = 300.0;
        style.spacing.window_margin = Margin::same(16);
    });
}

fn build_visuals(kind: ThemeKind, p: M3Palette) -> Visuals {
    let mut v = match kind {
        ThemeKind::LightExpressive => Visuals::light(),
        ThemeKind::DarkExpressive | ThemeKind::HighContrast => Visuals::dark(),
    };
    let border_w = if p.is_high_contrast { 2.0 } else { 1.0 };

    v.panel_fill = p.canvas;
    v.window_fill = p.surface_card;
    v.faint_bg_color = p.surface_subcard;
    v.extreme_bg_color = p.surface_subcard;
    v.override_text_color = Some(p.text_primary);
    v.hyperlink_color = p.primary;
    v.warn_fg_color = if p.is_high_contrast {
        p.primary
    } else {
        Color32::from_rgb(245, 190, 70)
    };
    v.error_fg_color = p.on_error_container;

    v.window_corner_radius = CornerRadius::same(18);
    v.window_stroke = Stroke::new(border_w, p.outline);
    v.selection.bg_fill = p.primary_container;
    v.selection.stroke = Stroke::new(2.0, p.primary);

    // Non-interactive
    v.widgets.noninteractive.bg_fill = p.surface_card;
    v.widgets.noninteractive.weak_bg_fill = p.surface_subcard;
    v.widgets.noninteractive.bg_stroke = Stroke::new(border_w, p.outline_subtle);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.5, p.text_primary);
    v.widgets.noninteractive.corner_radius = CornerRadius::same(14);

    // Inactive controls (pill-rounded inputs / dropdowns / buttons)
    v.widgets.inactive.bg_fill = p.surface_subcard;
    v.widgets.inactive.weak_bg_fill = p.secondary_container;
    v.widgets.inactive.bg_stroke = Stroke::new(border_w, p.outline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.5, p.text_primary);
    v.widgets.inactive.corner_radius = CornerRadius::same(22);

    // Hovered
    v.widgets.hovered.bg_fill = p.surface_hover;
    v.widgets.hovered.weak_bg_fill = p.surface_hover;
    v.widgets.hovered.bg_stroke = Stroke::new(2.0, p.primary);
    v.widgets.hovered.fg_stroke = Stroke::new(1.8, p.text_primary);
    v.widgets.hovered.corner_radius = CornerRadius::same(22);

    // Active / Pressed
    v.widgets.active.bg_fill = p.primary;
    v.widgets.active.weak_bg_fill = p.primary_container;
    v.widgets.active.bg_stroke = Stroke::new(2.0, p.primary);
    v.widgets.active.fg_stroke = Stroke::new(2.0, p.on_primary);
    v.widgets.active.corner_radius = CornerRadius::same(22);

    // Open combo
    v.widgets.open.bg_fill = p.primary_container;
    v.widgets.open.weak_bg_fill = p.primary_container;
    v.widgets.open.bg_stroke = Stroke::new(2.0, p.primary);
    v.widgets.open.fg_stroke = Stroke::new(1.8, p.on_primary_container);
    v.widgets.open.corner_radius = CornerRadius::same(22);

    v
}

// ============================================================================
// Material 3 Expressive Reusable Components (Zero External Crates)
// ============================================================================

/// Tiêu đề đầu trang phong cách Android 17 Settings (chữ lớn rõ + mô tả phụ mềm).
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
    ui.add_space(12.0);
}

/// Thẻ nhóm tùy chọn (Grouped Card) bo góc lớn `18 px`, nền tách lớp rõ với canvas.
pub fn m3_card(
    ui: &mut egui::Ui,
    p: M3Palette,
    title: &str,
    subtitle: Option<&str>,
    add_contents: impl FnOnce(&mut egui::Ui),
) {
    let border_w = if p.is_high_contrast { 2.0 } else { 1.0 };
    Frame::new()
        .fill(p.surface_card)
        .stroke(Stroke::new(border_w, p.outline_subtle))
        .corner_radius(CornerRadius::same(18))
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
    ui.add_space(12.0);
}

/// Thẻ con (Subcard) nằm bên trong một Grouped Card (ví dụ từng mục lệnh hoặc model).
pub fn m3_subcard(ui: &mut egui::Ui, p: M3Palette, add_contents: impl FnOnce(&mut egui::Ui)) {
    let border_w = if p.is_high_contrast { 1.5 } else { 1.0 };
    Frame::new()
        .fill(p.surface_subcard)
        .stroke(Stroke::new(border_w, p.outline_subtle))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
    ui.add_space(8.0);
}

/// Công tắc gạt Material 3 Expressive (pill switch đầu gạt lớn, hàng bấm tối thiểu 48 px,
/// hỗ trợ AccessKit / Narrator qua `WidgetInfo::selected(Role::CheckBox, ...)`).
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

        // Nền hover mềm cho toàn hàng để dễ nhìn khi di chuột / dùng Mouse Grid
        if response.hovered() || response.has_focus() {
            painter.rect_filled(rect, CornerRadius::same(14), p.surface_hover);
            if p.is_high_contrast || response.has_focus() {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(14),
                    Stroke::new(2.0, p.primary),
                    StrokeKind::Inside,
                );
            }
        }

        // Track switch Material 3 (58×34 px pill) đặt bên phải hàng
        let track_size = vec2(58.0, 34.0);
        let track_rect = egui::Rect::from_center_size(
            pos2(rect.right() - 10.0 - track_size.x * 0.5, rect.center().y),
            track_size,
        );
        let track_radius = CornerRadius::same(17);

        let track_fill = if *value { p.primary } else { p.surface_subcard };
        let track_stroke = if *value {
            Stroke::new(if p.is_high_contrast { 2.0 } else { 0.0 }, p.on_primary)
        } else {
            Stroke::new(2.0, p.outline)
        };
        painter.rect(
            track_rect,
            track_radius,
            track_fill,
            track_stroke,
            StrokeKind::Inside,
        );

        // Đầu gạt tròn lớn (26 px khi bật, 20 px khi tắt)
        let thumb_r = egui::lerp(10.0..=13.0, how_on);
        let cx = egui::lerp(
            (track_rect.left() + 17.0)..=(track_rect.right() - 17.0),
            how_on,
        );
        let cy = track_rect.center().y;
        let thumb_color = if *value {
            p.on_primary
        } else if p.is_high_contrast {
            Color32::WHITE
        } else {
            p.text_secondary
        };
        painter.circle_filled(pos2(cx, cy), thumb_r, thumb_color);

        // Dấu chỉ thị đa giác quan (không chỉ dựa vào màu): vạch dọc nhỏ khi bật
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
        let text_left = rect.left() + 10.0;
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

/// Nút bấm chính dạng viên thuốc (Filled Pill Button, cao tối thiểu 44 px).
pub fn m3_primary_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_primary))
        .fill(p.primary)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 0.0 },
            p.outline,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(108.0, 44.0));
    ui.add(btn)
}

/// Nút bấm phụ dạng viên thuốc (Tonal Pill Button, cao tối thiểu 44 px).
pub fn m3_tonal_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_secondary_container))
        .fill(p.secondary_container)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.0 },
            p.outline_subtle,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(88.0, 44.0));
    ui.add(btn)
}

/// Nút bấm viền dạng viên thuốc (Outlined Pill Button, cao tối thiểu 44 px).
pub fn m3_outlined_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).color(p.text_primary))
        .fill(Color32::TRANSPARENT)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.5 },
            p.outline,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(88.0, 44.0));
    ui.add(btn)
}

/// Nút bấm cảnh báo / xóa dạng viên thuốc (Error Tonal Pill Button, cao tối thiểu 44 px).
pub fn m3_danger_button(ui: &mut egui::Ui, p: M3Palette, text: &str) -> egui::Response {
    let btn = egui::Button::new(RichText::new(text).strong().color(p.on_error_container))
        .fill(p.error_container)
        .stroke(Stroke::new(
            if p.is_high_contrast { 2.0 } else { 1.0 },
            p.on_error_container,
        ))
        .corner_radius(CornerRadius::same(24))
        .min_size(vec2(84.0, 44.0));
    ui.add(btn)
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

fn draw_nav_icon(painter: &egui::Painter, center: egui::Pos2, icon: NavIcon, color: Color32) {
    let stroke = Stroke::new(1.8, color);
    let thin = Stroke::new(1.4, color);
    match icon {
        NavIcon::General => {
            // Hai thanh trượt cài đặt kiểu Material 3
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
            // Micro tối giản (viên thuốc + đế)
            let capsule =
                egui::Rect::from_center_size(pos2(center.x, center.y - 2.5), vec2(6.5, 9.5));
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
            // Quả địa cầu tối giản (ngôn ngữ song ngữ)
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
            // Hộp lệnh (>_)
            let box_rect = egui::Rect::from_center_size(center, vec2(15.0, 12.5));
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
            // Khối mô hình AI (hình thoi + lớp nền)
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
            // Vòng tròn tâm ngắm trợ năng / Mouse Grid
            painter.circle_stroke(center, 7.2, stroke);
            painter.circle_filled(center, 2.3, color);
        }
        NavIcon::About => {
            // Vòng tròn thông tin (i)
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

/// Mục điều hướng bên trái (Android Settings Navigation Rail item) với pill nền mềm khi đang chọn.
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
            }
        } else if response.hovered() {
            painter.rect_filled(rect, pill_radius, p.surface_hover);
        }

        let fg = if selected {
            p.on_primary_container
        } else {
            p.text_primary
        };

        // Vạch nhấn bên trái khi đang chọn (tăng độ nhận diện đa giác quan)
        if selected {
            let bar = egui::Rect::from_center_size(
                pos2(rect.left() + 10.0, rect.center().y),
                vec2(4.0, 20.0),
            );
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

/// Nhãn trạng thái dạng viên thuốc nhỏ (Material 3 Assist Chip).
pub fn m3_chip(ui: &mut egui::Ui, p: M3Palette, text: &str, tone: ChipTone) {
    let (bg, fg) = match tone {
        ChipTone::Primary => (p.primary_container, p.on_primary_container),
        ChipTone::Success => (p.tertiary_container, p.on_tertiary_container),
        ChipTone::Neutral => (p.secondary_container, p.on_secondary_container),
        ChipTone::Danger => (p.error_container, p.on_error_container),
    };
    Frame::new()
        .fill(bg)
        .stroke(Stroke::new(if p.is_high_contrast { 1.5 } else { 0.0 }, fg))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::symmetric(12, 5))
        .show(ui, |ui| {
            ui.label(RichText::new(text).size(12.5).strong().color(fg));
        });
}

/// Thanh tiến trình dạng viên thuốc (Material 3 Expressive rounded progress bar).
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
            let fill_rect = egui::Rect::from_min_size(rect.min, vec2(fill_w, rect.height()));
            painter.rect_filled(fill_rect, radius, p.primary_container);
        }
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(13.5),
            p.text_primary,
        );
    }
}
