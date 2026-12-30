//! Hệ thống kiểm tra và thông báo cập nhật phiên bản trong ứng dụng (`vocalis-settings.exe`).
//! - Tuyệt đối không chạy trong tiến trình chính `vocalis.exe` (giữ cam kết 100% offline).
//! - Không nhúng GitHub Token vào client; chỉ truy vấn URL HTTPS công khai nếu người dùng cấu hình
//!   biến môi trường `VOCALIS_UPDATE_FEED_URL`.
//! - Có cache, giới hạn tần suất (6 giờ), xử lý lỗi/mất mạng êm ái và so sánh SemVer 2.0.0 chuẩn xác.

use std::cmp::Ordering;
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crossbeam_channel::{Receiver, Sender, bounded};
use eframe::egui;
use serde::{Deserialize, Serialize};

use crate::theme::{ChipTone, M3Palette, m3_chip, m3_outlined_button, m3_primary_button};

const EMBEDDED_MANIFEST_JSON: &str = include_str!("../../../update-manifest.json");
const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");
const CHECK_INTERVAL_SECS: u64 = 6 * 60 * 60; // 6 giờ
const SNOOZE_DURATION_SECS: u64 = 24 * 60 * 60; // 24 giờ

/// Phiên bản theo chuẩn Semantic Versioning 2.0.0 (`MAJOR.MINOR.PATCH[-prerelease]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemVer {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
}

impl SemVer {
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        let s = raw.trim().trim_start_matches(['v', 'V']);
        let core_and_pre = s.split('+').next()?;
        let (core, pre) = match core_and_pre.split_once('-') {
            Some((c, p)) => (c, Some(p.to_string())),
            None => (core_and_pre, None),
        };
        let mut parts = core.split('.');
        let major = parts.next()?.parse().ok()?;
        let minor = parts.next()?.parse().ok()?;
        let patch = parts.next()?.parse().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
            pre,
        })
    }
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> Ordering {
        self.major
            .cmp(&other.major)
            .then(self.minor.cmp(&other.minor))
            .then(self.patch.cmp(&other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (None, None) => Ordering::Equal,
                (None, Some(_)) => Ordering::Greater, // 1.0.0 > 1.0.0-alpha
                (Some(_), None) => Ordering::Less,
                (Some(a), Some(b)) => a.cmp(b),
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateManifest {
    pub version: String,
    #[serde(default)]
    pub release_date: String,
    #[serde(default)]
    pub title: String,
    #[serde(default)]
    pub features: Vec<String>,
    #[serde(default)]
    pub improvements: Vec<String>,
    #[serde(default)]
    pub fixes: Vec<String>,
    #[serde(default)]
    pub important_notes: Vec<String>,
    #[serde(default)]
    pub release_url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct UpdateState {
    #[serde(default)]
    pub last_seen_version: Option<String>,
    #[serde(default)]
    pub dismissed_version: Option<String>,
    #[serde(default)]
    pub snoozed_until_unix: u64,
    #[serde(default)]
    pub last_checked_unix: u64,
    #[serde(default)]
    pub cached_manifest: Option<UpdateManifest>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdatePopupKind {
    NewVersionAvailable,
    JustUpgraded,
}

#[derive(Debug, Clone)]
pub enum UpdateCheckEvent {
    Fetched(UpdateManifest),
    UpToDate,
    OfflineOrError(String),
}

pub struct UpdateChecker {
    state_path: PathBuf,
    pub state: UpdateState,
    pub current_manifest: UpdateManifest,
    pub pending_popup: Option<(UpdatePopupKind, UpdateManifest)>,
    pub show_details_modal: bool,
    pub checking: bool,
    pub last_status: String,
    rx: Option<Receiver<UpdateCheckEvent>>,
}

impl UpdateChecker {
    #[must_use]
    pub fn new(config_dir: &Path) -> Self {
        let state_path = config_dir.join("update_state.json");
        let state = load_state(&state_path);
        let current_manifest: UpdateManifest = serde_json::from_str(EMBEDDED_MANIFEST_JSON)
            .unwrap_or_else(|_| UpdateManifest {
                version: CURRENT_VERSION.to_string(),
                title: format!("Vocalis v{CURRENT_VERSION}"),
                ..Default::default()
            });

        let mut checker = Self {
            state_path,
            state,
            current_manifest,
            pending_popup: None,
            show_details_modal: false,
            checking: false,
            last_status: "Chưa kiểm tra từ máy chủ.".to_string(),
            rx: None,
        };

        checker.detect_post_upgrade();
        checker
    }

    fn now_unix() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0)
    }

    fn detect_post_upgrade(&mut self) {
        let Some(cur) = SemVer::parse(CURRENT_VERSION) else {
            return;
        };
        if let Some(prev_str) = &self.state.last_seen_version {
            if let Some(prev) = SemVer::parse(prev_str) {
                if cur > prev {
                    self.pending_popup =
                        Some((UpdatePopupKind::JustUpgraded, self.current_manifest.clone()));
                    self.last_status =
                        format!("Đã nâng cấp từ v{prev_str} lên v{CURRENT_VERSION}.");
                }
            }
        } else {
            self.state.last_seen_version = Some(CURRENT_VERSION.to_string());
            let _ = save_state(&self.state_path, &self.state);
        }
    }

    /// Tự động kiểm tra nền nếu đã quá chu kỳ cache (`CHECK_INTERVAL_SECS`) và có cấu hình feed URL.
    pub fn maybe_auto_check(&mut self, ctx: &egui::Context) {
        let now = Self::now_unix();
        if now.saturating_sub(self.state.last_checked_unix) < CHECK_INTERVAL_SECS {
            return;
        }
        if std::env::var("VOCALIS_UPDATE_FEED_URL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .is_some()
        {
            self.trigger_check(ctx, false);
        }
    }

    /// Khởi chạy kiểm tra cập nhật không chặn UI.
    pub fn trigger_check(&mut self, ctx: &egui::Context, manual: bool) {
        if self.checking {
            return;
        }
        let feed_url = std::env::var("VOCALIS_UPDATE_FEED_URL")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());

        let Some(url) = feed_url else {
            self.state.last_checked_unix = Self::now_unix();
            let _ = save_state(&self.state_path, &self.state);
            if manual {
                self.last_status = format!(
                    "Đang dùng bản v{CURRENT_VERSION} (chế độ offline — chưa cấu hình nguồn cập nhật)."
                );
            }
            return;
        };

        if !url.starts_with("https://") {
            self.last_status = "Nguồn cập nhật bị từ chối (chỉ chấp nhận HTTPS).".to_string();
            return;
        }

        let (tx, rx): (Sender<UpdateCheckEvent>, Receiver<UpdateCheckEvent>) = bounded(1);
        self.rx = Some(rx);
        self.checking = true;
        self.last_status = "Đang kiểm tra phiên bản mới...".to_string();
        let ctx_clone = ctx.clone();

        thread::spawn(move || {
            let agent = ureq::Agent::config_builder()
                .timeout_global(Some(Duration::from_secs(6)))
                .build()
                .new_agent();
            let evt = match agent.get(&url).call() {
                Ok(mut resp) => match resp.body_mut().read_to_string() {
                    Ok(body) => match serde_json::from_str::<UpdateManifest>(&body) {
                        Ok(manifest) => {
                            if is_newer(&manifest.version, CURRENT_VERSION) {
                                UpdateCheckEvent::Fetched(manifest)
                            } else {
                                UpdateCheckEvent::UpToDate
                            }
                        }
                        Err(e) => UpdateCheckEvent::OfflineOrError(format!(
                            "Dữ liệu cập nhật không hợp lệ: {e}"
                        )),
                    },
                    Err(e) => {
                        UpdateCheckEvent::OfflineOrError(format!("Không đọc được dữ liệu: {e}"))
                    }
                },
                Err(e) => {
                    UpdateCheckEvent::OfflineOrError(format!("Không kết nối được máy chủ: {e}"))
                }
            };
            let _ = tx.send(evt);
            ctx_clone.request_repaint();
        });
    }

    pub fn poll(&mut self) {
        let Some(rx) = &self.rx else {
            return;
        };
        if let Ok(evt) = rx.try_recv() {
            self.checking = false;
            self.rx = None;
            let now = Self::now_unix();
            self.state.last_checked_unix = now;

            match evt {
                UpdateCheckEvent::Fetched(manifest) => {
                    self.state.cached_manifest = Some(manifest.clone());
                    let ver = manifest.version.clone();
                    self.last_status = format!("Có phiên bản mới: v{ver}");
                    if should_show_popup(&self.state, &ver, now) {
                        self.pending_popup = Some((UpdatePopupKind::NewVersionAvailable, manifest));
                    }
                }
                UpdateCheckEvent::UpToDate => {
                    self.last_status =
                        format!("Bạn đang dùng phiên bản mới nhất (v{CURRENT_VERSION}).");
                }
                UpdateCheckEvent::OfflineOrError(err) => {
                    self.last_status = format!("Ngoại tuyến / bỏ qua kiểm tra cập nhật: {err}");
                }
            }
            let _ = save_state(&self.state_path, &self.state);
        }
    }

    pub fn acknowledge_current(&mut self, version: &str) {
        self.state.dismissed_version = Some(version.to_string());
        self.state.last_seen_version = Some(CURRENT_VERSION.to_string());
        self.pending_popup = None;
        let _ = save_state(&self.state_path, &self.state);
    }

    pub fn snooze(&mut self) {
        self.state.snoozed_until_unix = Self::now_unix() + SNOOZE_DURATION_SECS;
        self.pending_popup = None;
        let _ = save_state(&self.state_path, &self.state);
    }

    /// Hiển thị popup cập nhật nếu có và không làm gián đoạn tác vụ đang tải model.
    pub fn show_popup_if_ready(
        &mut self,
        ctx: &egui::Context,
        p: M3Palette,
        busy_downloading: bool,
    ) {
        if busy_downloading {
            return;
        }
        let Some((kind, manifest)) = self.pending_popup.clone() else {
            return;
        };

        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.snooze();
            return;
        }

        let heading = match kind {
            UpdatePopupKind::NewVersionAvailable => "Đã có bản cập nhật mới",
            UpdatePopupKind::JustUpgraded => "Vocalis đã được nâng cấp",
        };

        let mut close_ack = false;
        let mut close_snooze = false;
        let mut open_details = false;

        egui::Window::new(heading)
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0))
            .default_width(460.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface_card)
                    .stroke(egui::Stroke::new(1.5, p.outline_subtle))
                    .corner_radius(egui::CornerRadius::same(20))
                    .shadow(p.card_shadow())
                    .inner_margin(egui::Margin::same(22)),
            )
            .show(ctx, |ui| {
                ui.horizontal_wrapped(|ui| {
                    m3_chip(
                        ui,
                        p,
                        &format!("Hiện tại: v{CURRENT_VERSION}"),
                        ChipTone::Neutral,
                    );
                    m3_chip(
                        ui,
                        p,
                        &format!("Phiên bản: v{}", manifest.version),
                        ChipTone::Primary,
                    );
                    if !manifest.release_date.is_empty() {
                        m3_chip(ui, p, &manifest.release_date, ChipTone::Success);
                    }
                });
                ui.add_space(10.0);

                if !manifest.features.is_empty() {
                    ui.label(
                        egui::RichText::new("✨ Tính năng mới")
                            .strong()
                            .color(p.text_primary),
                    );
                    for item in manifest.features.iter().take(4) {
                        ui.label(format!("• {item}"));
                    }
                    ui.add_space(6.0);
                }
                if !manifest.improvements.is_empty() {
                    ui.label(
                        egui::RichText::new("🛠️ Cải tiến")
                            .strong()
                            .color(p.text_primary),
                    );
                    for item in manifest.improvements.iter().take(3) {
                        ui.label(format!("• {item}"));
                    }
                    ui.add_space(6.0);
                }
                if !manifest.fixes.is_empty() {
                    ui.label(
                        egui::RichText::new("🐛 Khắc phục lỗi")
                            .strong()
                            .color(p.text_primary),
                    );
                    for item in manifest.fixes.iter().take(3) {
                        ui.label(format!("• {item}"));
                    }
                    ui.add_space(6.0);
                }

                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if m3_primary_button(ui, p, "Đã hiểu").clicked() {
                        close_ack = true;
                    }
                    if m3_outlined_button(ui, p, "Xem chi tiết").clicked() {
                        open_details = true;
                    }
                    if m3_outlined_button(ui, p, "Để sau").clicked() {
                        close_snooze = true;
                    }
                });
            });

        if close_ack {
            self.acknowledge_current(&manifest.version);
        } else if close_snooze {
            self.snooze();
        }
        if open_details {
            self.show_details_modal = true;
            self.acknowledge_current(&manifest.version);
        }
    }

    pub fn show_details_window(&mut self, ctx: &egui::Context, p: M3Palette) {
        if !self.show_details_modal {
            return;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_details_modal = false;
            return;
        }
        let manifest = self
            .state
            .cached_manifest
            .clone()
            .unwrap_or_else(|| self.current_manifest.clone());

        let mut open = self.show_details_modal;
        egui::Window::new(format!("Chi tiết phiên bản v{}", manifest.version))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_width(520.0)
            .frame(
                egui::Frame::new()
                    .fill(p.surface_card)
                    .stroke(egui::Stroke::new(1.0, p.outline_subtle))
                    .corner_radius(egui::CornerRadius::same(18))
                    .shadow(p.card_shadow())
                    .inner_margin(egui::Margin::same(18)),
            )
            .show(ctx, |ui| {
                ui.label(
                    egui::RichText::new(format!(
                        "Ngày phát hành: {}",
                        if manifest.release_date.is_empty() {
                            "Không rõ"
                        } else {
                            &manifest.release_date
                        }
                    ))
                    .color(p.text_secondary),
                );
                ui.add_space(8.0);
                render_section(ui, p, "✨ Tính năng mới", &manifest.features);
                render_section(ui, p, "🛠️ Cải tiến", &manifest.improvements);
                render_section(ui, p, "🐛 Khắc phục lỗi", &manifest.fixes);
                render_section(ui, p, "⚠️ Lưu ý quan trọng", &manifest.important_notes);
            });
        self.show_details_modal = open;
    }
}

fn render_section(ui: &mut egui::Ui, p: M3Palette, title: &str, items: &[String]) {
    if items.is_empty() {
        return;
    }
    ui.label(egui::RichText::new(title).strong().color(p.text_primary));
    for item in items {
        ui.label(format!("• {item}"));
    }
    ui.add_space(6.0);
}

#[must_use]
pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (SemVer::parse(candidate), SemVer::parse(current)) {
        (Some(c), Some(cur)) => c > cur,
        _ => false,
    }
}

#[must_use]
pub fn should_show_popup(state: &UpdateState, version: &str, now_unix: u64) -> bool {
    if state.dismissed_version.as_deref() == Some(version) {
        return false;
    }
    if now_unix < state.snoozed_until_unix {
        return false;
    }
    true
}

fn load_state(path: &Path) -> UpdateState {
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_state(path: &Path, state: &UpdateState) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(state).unwrap_or_else(|_| "{}".to_string());
    fs::write(path, json)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn semver_compares_correctly_beyond_strings() {
        assert!(is_newer("0.1.10", "0.1.9"));
        assert!(is_newer("0.2.0", "0.1.99"));
        assert!(is_newer("1.0.0", "0.9.9"));
        assert!(is_newer("1.0.0", "1.0.0-alpha.1"));
        assert!(!is_newer("0.1.0", "0.1.0"));
        assert!(!is_newer("0.0.9", "0.1.0"));
        assert!(!is_newer("invalid", "0.1.0"));
    }

    #[test]
    fn dismissed_and_snoozed_suppress_popup() {
        let mut st = UpdateState::default();
        assert!(should_show_popup(&st, "0.2.0", 1_000));

        st.dismissed_version = Some("0.2.0".to_string());
        assert!(!should_show_popup(&st, "0.2.0", 2_000));
        assert!(should_show_popup(&st, "0.3.0", 2_000));

        st.dismissed_version = None;
        st.snoozed_until_unix = 5_000;
        assert!(!should_show_popup(&st, "0.2.0", 4_999));
        assert!(should_show_popup(&st, "0.2.0", 5_000));
    }

    #[test]
    fn embedded_manifest_parses_valid_json() {
        let parsed: UpdateManifest =
            serde_json::from_str(EMBEDDED_MANIFEST_JSON).expect("valid embedded manifest");
        assert!(SemVer::parse(&parsed.version).is_some());
    }
}
