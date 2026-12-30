//! Ứng dụng Cài đặt Vocalis (`eframe`/`egui` + `glow` + `AccessKit`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use core_common::{
    ActionSpec, BenchmarkDto, CommandDef, CommandsFile, DeviceDto, EngineStatusDto, IntOrSlot,
    IpcCommand, IpcEvent, IpcResponse, Lang, LangChoice, Phrases, ReloadConfigDto, Settings,
    SettingsNavAction, TestCommandDto, VocalisPaths,
};
use eframe::egui;
use tracing::{info, warn};

use crate::downloader::{
    ActiveDownload, DownloadEvent, InstalledWhisperModel, ManifestModel, load_manifest,
    scan_installed_whisper_models,
};
use crate::ipc_client::{IpcClient, IpcUiMsg, PendingRequests};
use crate::pages::{self, SettingsPage};
use crate::theme::{
    ChipTone, M3Palette, ThemeKind, apply_theme, install_vietnamese_fonts, m3_chip, m3_nav_item,
    m3_outlined_button, m3_primary_button, paint_ambient_backdrop, paint_glass_specular,
};
use crate::update_checker::UpdateChecker;

const DEFAULT_COMMANDS_TOML: &str = include_str!("../../../assets/commands.default.toml");

pub struct NoiseCalibration {
    pub started_at: Instant,
    pub samples: Vec<f32>,
}

#[derive(Debug, Clone)]
pub struct LearnUiState {
    pub command_id: String,
    pub collected: u8,
    pub total: u8,
    pub last_sample: String,
    pub samples: Vec<String>,
    pub suggested: Option<String>,
    pub oov: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionFormKind {
    Launch,
    KeyCombo,
    TypeText,
    Click,
    KeepExisting,
}

impl ActionFormKind {
    pub const ALL: &'static [Self] = &[
        Self::Launch,
        Self::KeyCombo,
        Self::TypeText,
        Self::Click,
        Self::KeepExisting,
    ];

    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Launch => "Mở ứng dụng (launch)",
            Self::KeyCombo => "Tổ hợp phím (key)",
            Self::TypeText => "Gõ văn bản (type)",
            Self::Click => "Nhấp chuột (click)",
            Self::KeepExisting => "Giữ hành động hiện tại",
        }
    }
}

#[derive(Debug, Clone)]
pub struct CommandEditorForm {
    pub is_new: bool,
    pub id: String,
    pub phrases_vi: String,
    pub phrases_en: String,
    pub aliases: String,
    pub modes: Vec<String>,
    pub dangerous: bool,
    pub disabled: bool,
    pub action_kind: ActionFormKind,
    pub param_a: String,
    pub click_count: u8,
    pub existing_action: ActionSpec,
    pub existing_slots: BTreeMap<String, core_common::SlotDef>,
}

impl CommandEditorForm {
    #[must_use]
    pub fn new_empty() -> Self {
        Self {
            is_new: true,
            id: "user.my_macro".to_string(),
            phrases_vi: "mở máy tính".to_string(),
            phrases_en: String::new(),
            aliases: String::new(),
            modes: vec!["command".to_string()],
            dangerous: false,
            disabled: false,
            action_kind: ActionFormKind::Launch,
            param_a: "calc.exe".to_string(),
            click_count: 1,
            existing_action: ActionSpec::Launch {
                target: "calc.exe".to_string(),
                args: Vec::new(),
                working_dir: None,
            },
            existing_slots: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn from_def(def: &CommandDef) -> Self {
        let (action_kind, param_a, click_count) = match &def.action {
            ActionSpec::Launch { target, .. } => (ActionFormKind::Launch, target.clone(), 1),
            ActionSpec::Key { combo, .. } => (ActionFormKind::KeyCombo, combo.clone(), 1),
            ActionSpec::Type { text } => (ActionFormKind::TypeText, text.clone(), 1),
            ActionSpec::Click { button, count } => (ActionFormKind::Click, button.clone(), *count),
            _ => (ActionFormKind::KeepExisting, String::new(), 1),
        };
        Self {
            is_new: false,
            id: def.id.clone(),
            phrases_vi: def.phrases.vi.join(", "),
            phrases_en: def.phrases.en.join(", "),
            aliases: def.aliases.join(", "),
            modes: def.modes.clone(),
            dangerous: def.dangerous,
            disabled: def.disabled,
            action_kind,
            param_a,
            click_count,
            existing_action: def.action.clone(),
            existing_slots: def.slots.clone(),
        }
    }

    #[must_use]
    pub fn to_command_def(&self) -> Option<CommandDef> {
        let id = self.id.trim().to_string();
        if id.is_empty() {
            return None;
        }
        let vi = split_csv(&self.phrases_vi);
        let en = split_csv(&self.phrases_en);
        let aliases = split_csv(&self.aliases);
        if vi.is_empty() && en.is_empty() && aliases.is_empty() {
            return None;
        }

        let action = match self.action_kind {
            ActionFormKind::Launch => ActionSpec::Launch {
                target: self.param_a.trim().to_string(),
                args: Vec::new(),
                working_dir: None,
            },
            ActionFormKind::KeyCombo => ActionSpec::Key {
                combo: self.param_a.trim().to_string(),
                repeat: IntOrSlot::Int(1),
            },
            ActionFormKind::TypeText => ActionSpec::Type {
                text: self.param_a.clone(),
            },
            ActionFormKind::Click => ActionSpec::Click {
                button: if self.param_a.trim().is_empty() {
                    "left".to_string()
                } else {
                    self.param_a.trim().to_string()
                },
                count: self.click_count.max(1),
            },
            ActionFormKind::KeepExisting => self.existing_action.clone(),
        };

        Some(CommandDef {
            id,
            phrases: Phrases { vi, en },
            aliases,
            modes: if self.modes.is_empty() {
                vec!["command".to_string()]
            } else {
                self.modes.clone()
            },
            slots: self.existing_slots.clone(),
            dangerous: self.dangerous,
            min_confidence: None,
            disabled: self.disabled,
            action,
        })
    }
}

pub struct SettingsApp {
    pub paths: VocalisPaths,
    pub settings: Settings,
    pub default_commands: CommandsFile,
    pub user_commands: CommandsFile,
    pub merged_commands: Vec<CommandDef>,
    pub manifest: Vec<ManifestModel>,

    pub page: SettingsPage,
    pub prev_page: SettingsPage,
    pub theme: ThemeKind,
    pub ui_scale: f32,
    pub dirty: bool,

    // Buffers phụ cho trang Chung & Ngôn ngữ
    pub wake_words_buf: String,
    pub sleep_words_buf: String,
    pub new_per_app_exe: String,
    pub new_per_app_strategy: String,

    // Trạng thái IPC & thiết bị âm thanh
    pub ipc: IpcClient,
    pub pending: PendingRequests,
    pub engine_status: Option<EngineStatusDto>,
    pub devices: Vec<DeviceDto>,
    pub mic_rms: f32,
    pub mic_vad: bool,
    pub mic_subscribed: bool,
    pub calibration: Option<NoiseCalibration>,

    // Trạng thái Lệnh & Học cách tôi nói
    pub cmd_search: String,
    pub cmd_lang_filter: Option<Lang>,
    pub cmd_editor: Option<CommandEditorForm>,
    pub test_phrase_buf: String,
    pub test_phrase_lang: Lang,
    pub last_test_result: Option<String>,
    pub learn_state: Option<LearnUiState>,
    pub cmd_io_path: String,

    // Trạng thái Model & Benchmark
    pub active_download: Option<ActiveDownload>,
    pub installed_whisper_models: Vec<InstalledWhisperModel>,
    pub import_model_path: String,
    pub import_model_sha256: String,
    pub auto_select_imported: bool,
    pub benchmark_running: bool,
    pub last_benchmark: Option<BenchmarkDto>,

    // Kiểm tra & thông báo cập nhật phiên bản (chỉ trong Settings, không ảnh hưởng vocalis.exe)
    pub update_checker: UpdateChecker,

    // Thông báo ngắn cuối màn hình
    toast: Option<(String, Instant)>,
    exit_deadline: Option<Instant>,
}

impl SettingsApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        initial_page: SettingsPage,
        exit_after_secs: Option<u64>,
    ) -> Self {
        install_vietnamese_fonts(&cc.egui_ctx);

        let paths = VocalisPaths::discover().unwrap_or_else(|_| VocalisPaths {
            config_dir: Path::new(".").to_path_buf(),
            data_local_dir: Path::new(".").to_path_buf(),
        });

        let settings = load_settings_or_default(&paths);
        let default_commands: CommandsFile =
            toml::from_str(DEFAULT_COMMANDS_TOML).unwrap_or_default();
        let user_commands = load_user_commands_or_default(&paths);
        let merged_commands = CommandsFile::merge(&default_commands, &user_commands);
        let manifest = load_manifest();
        let installed_whisper_models = scan_installed_whisper_models(&paths);

        // Đọc theme đã lưu trong `settings.toml` (mặc định Liquid Glass Dark; giữ tùy chọn Light & High Contrast).
        let theme = ThemeKind::from_slug(&settings.overlay.theme);
        let ui_scale = 1.1;
        apply_theme(&cc.egui_ctx, theme, ui_scale);

        let wake_words_buf = settings.general.wake_words.join(", ");
        let sleep_words_buf = settings.general.sleep_words.join(", ");

        let ipc = IpcClient::spawn(cc.egui_ctx.clone());
        let mut update_checker = UpdateChecker::new(&paths.config_dir);
        update_checker.maybe_auto_check(&cc.egui_ctx);

        Self {
            paths,
            settings,
            default_commands,
            user_commands,
            merged_commands,
            manifest,
            page: initial_page,
            prev_page: initial_page,
            theme,
            ui_scale,
            dirty: false,
            wake_words_buf,
            sleep_words_buf,
            new_per_app_exe: String::new(),
            new_per_app_strategy: "clipboard".to_string(),
            ipc,
            pending: PendingRequests::default(),
            engine_status: None,
            devices: Vec::new(),
            mic_rms: 0.0,
            mic_vad: false,
            mic_subscribed: false,
            calibration: None,
            cmd_search: String::new(),
            cmd_lang_filter: None,
            cmd_editor: None,
            test_phrase_buf: String::new(),
            test_phrase_lang: Lang::Vi,
            last_test_result: None,
            learn_state: None,
            cmd_io_path: String::new(),
            active_download: None,
            installed_whisper_models,
            import_model_path: String::new(),
            import_model_sha256: String::new(),
            auto_select_imported: true,
            benchmark_running: false,
            last_benchmark: None,
            update_checker,
            toast: None,
            exit_deadline: exit_after_secs.map(|s| Instant::now() + Duration::from_secs(s)),
        }
    }

    #[must_use]
    pub fn palette(&self) -> M3Palette {
        self.theme.palette()
    }

    pub fn set_toast(&mut self, msg: impl Into<String>) {
        self.toast = Some((msg.into(), Instant::now() + Duration::from_secs(6)));
    }

    pub fn refresh_installed_whisper_models(&mut self) {
        self.installed_whisper_models = scan_installed_whisper_models(&self.paths);
    }

    /// Chọn model chính cho chế độ Đọc chính tả; nếu là PhoWhisper tự ép ngôn ngữ về Tiếng Việt (`vi`).
    pub fn select_whisper_model(&mut self, model_name_or_file: &str) {
        self.settings.dictation.whisper_model = model_name_or_file.to_string();
        if model_name_or_file
            .to_ascii_lowercase()
            .contains("phowhisper")
        {
            self.settings.dictation.language = LangChoice::Vi;
            self.set_toast(format!(
                "Đã chọn PhoWhisper ({model_name_or_file}) — tự cố định ngôn ngữ Tiếng Việt (vi). Bấm Lưu & Áp dụng để kích hoạt ngay."
            ));
        } else {
            self.set_toast(format!(
                "Đã chọn model {model_name_or_file}. Bấm Lưu & Áp dụng để kích hoạt ngay."
            ));
        }
        self.dirty = true;
    }

    pub fn rebuild_merged_commands(&mut self) {
        self.merged_commands = CommandsFile::merge(&self.default_commands, &self.user_commands);
    }

    pub fn upsert_user_command(&mut self, def: CommandDef) {
        if let Some(slot) = self
            .user_commands
            .command
            .iter_mut()
            .find(|c| c.id == def.id)
        {
            *slot = def;
        } else {
            self.user_commands.command.push(def);
        }
        self.rebuild_merged_commands();
        self.dirty = true;
        self.set_toast("Đã cập nhật lệnh trong danh sách (bấm Lưu để áp dụng ngay).");
    }

    pub fn delete_user_command(&mut self, id: &str) {
        self.user_commands.command.retain(|c| c.id != id);
        self.rebuild_merged_commands();
        self.dirty = true;
        self.set_toast(format!("Đã xóa macro {id} (bấm Lưu để áp dụng)."));
    }

    pub fn add_alias_to_command(&mut self, command_id: &str, alias: &str) {
        let mut target = self
            .merged_commands
            .iter()
            .find(|c| c.id == command_id)
            .cloned();
        if let Some(ref mut def) = target {
            if !def.aliases.iter().any(|a| a.eq_ignore_ascii_case(alias)) {
                def.aliases.push(alias.to_string());
            }
            self.upsert_user_command(def.clone());
            self.save_all();
        }
    }

    /// Ghi nguyên tử `settings.toml` + `commands.toml` (temp + rename) rồi yêu cầu engine hot-reload.
    pub fn save_all(&mut self) {
        if let Err(e) = self.paths.ensure_dirs() {
            self.set_toast(format!("Không tạo được thư mục cấu hình: {e}"));
            return;
        }

        let settings_toml = match toml::to_string_pretty(&self.settings) {
            Ok(s) => s,
            Err(e) => {
                self.set_toast(format!("Lỗi serialize settings.toml: {e}"));
                return;
            }
        };
        if let Err(e) = atomic_write(&self.paths.settings_file(), &settings_toml) {
            self.set_toast(format!("Lỗi lưu settings.toml: {e}"));
            return;
        }

        let commands_toml = match toml::to_string_pretty(&self.user_commands) {
            Ok(s) => s,
            Err(e) => {
                self.set_toast(format!("Lỗi serialize commands.toml: {e}"));
                return;
            }
        };
        if let Err(e) = atomic_write(&self.paths.commands_file(), &commands_toml) {
            self.set_toast(format!("Lỗi lưu commands.toml: {e}"));
            return;
        }

        self.dirty = false;
        if self.ipc.is_connected() {
            let id = self.ipc.send(IpcCommand::ReloadConfig);
            self.pending.track(id, "reload_config");
            self.set_toast("Đã lưu cấu hình — engine đang tự động nạp lại...");
        } else {
            self.set_toast("Đã lưu cấu hình vào %APPDATA%\\Vocalis (áp dụng khi mở vocalis.exe).");
        }
        info!("Saved settings.toml and commands.toml atomically");
    }

    fn poll_ipc(&mut self, ctx: &egui::Context) {
        while let Ok(msg) = self.ipc.ui_rx.try_recv() {
            match msg {
                IpcUiMsg::Connected(true) => {
                    let id1 = self.ipc.send(IpcCommand::GetStatus);
                    self.pending.track(id1, "get_status");
                    let id2 = self.ipc.send(IpcCommand::ListDevices);
                    self.pending.track(id2, "list_devices");
                    if self.page == SettingsPage::Audio {
                        let _ = self
                            .ipc
                            .send(IpcCommand::SubscribeMicLevel { enabled: true });
                        self.mic_subscribed = true;
                    }
                }
                IpcUiMsg::Connected(false) => {
                    self.mic_subscribed = false;
                }
                IpcUiMsg::Event(ev) => self.handle_ipc_event(ev, ctx),
                IpcUiMsg::Response(resp) => self.handle_ipc_response(resp),
            }
        }
    }

    fn handle_ipc_event(&mut self, ev: IpcEvent, ctx: &egui::Context) {
        match ev {
            IpcEvent::MicLevel { rms, vad } => {
                self.mic_rms = rms;
                self.mic_vad = vad;
                if let Some(cal) = &mut self.calibration {
                    cal.samples.push(rms);
                }
            }
            IpcEvent::LearnProgress {
                command_id,
                collected,
                total,
                last_sample,
            } => {
                if let Some(st) = &mut self.learn_state
                    && st.command_id == command_id
                {
                    st.collected = collected;
                    st.total = total;
                    st.last_sample = last_sample;
                }
            }
            IpcEvent::LearnResult {
                command_id,
                samples,
                suggested,
                oov,
            } => {
                if let Some(st) = &mut self.learn_state
                    && st.command_id == command_id
                {
                    st.collected = st.total;
                    st.samples = samples;
                    st.suggested = Some(suggested);
                    st.oov = oov;
                }
            }
            IpcEvent::SettingsNav { action } => match action {
                SettingsNavAction::NextPage => self.page = self.page.next(),
                SettingsNavAction::PrevPage => self.page = self.page.prev(),
                SettingsNavAction::GoToGeneral => self.page = SettingsPage::General,
                SettingsNavAction::GoToAudio => self.page = SettingsPage::Audio,
                SettingsNavAction::GoToLanguage => self.page = SettingsPage::Language,
                SettingsNavAction::GoToCommands => self.page = SettingsPage::Commands,
                SettingsNavAction::GoToModels => self.page = SettingsPage::Models,
                SettingsNavAction::GoToAccessibility => self.page = SettingsPage::Accessibility,
                SettingsNavAction::GoToAbout => self.page = SettingsPage::About,
                SettingsNavAction::Save => self.save_all(),
                SettingsNavAction::Close => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
                SettingsNavAction::FocusWindow => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
            },
            IpcEvent::StatusChanged(status) => {
                self.engine_status = Some(status);
            }
        }
    }

    fn handle_ipc_response(&mut self, resp: IpcResponse) {
        let Some(tag) = self.pending.take(resp.id) else {
            return;
        };
        if !resp.ok {
            let err = resp.error.unwrap_or_else(|| "Lỗi không rõ".to_string());
            if tag == "benchmark" {
                self.benchmark_running = false;
            }
            self.set_toast(format!("Engine báo lỗi ({tag}): {err}"));
            return;
        }
        let Some(data) = resp.data else {
            return;
        };

        match tag {
            "get_status" => {
                if let Ok(st) = serde_json::from_value::<EngineStatusDto>(data) {
                    self.engine_status = Some(st);
                }
            }
            "list_devices" => {
                if let Ok(devs) = serde_json::from_value::<Vec<DeviceDto>>(data) {
                    self.devices = devs;
                }
            }
            "test_command" => {
                if let Ok(dto) = serde_json::from_value::<TestCommandDto>(data) {
                    let match_str = dto
                        .matched_id
                        .map(|id| format!("Khớp lệnh: {id} (slots: {:?})", dto.slots))
                        .unwrap_or_else(|| "Không khớp lệnh nào.".to_string());
                    let oov_str = if dto.oov.is_empty() {
                        "Từ vựng Vosk: OK (0 từ OOV)".to_string()
                    } else {
                        format!("CẢNH BÁO OOV Vosk (không nhận được): {:?}", dto.oov)
                    };
                    self.last_test_result = Some(format!("{match_str} | {oov_str}"));
                }
            }
            "reload_config" => {
                if let Ok(dto) = serde_json::from_value::<ReloadConfigDto>(data) {
                    if dto.warnings.is_empty() {
                        self.set_toast("Engine đã áp dụng cấu hình mới thành công.");
                    } else {
                        self.set_toast(format!(
                            "Đã áp dụng cấu hình ({} cảnh báo): {}",
                            dto.warnings.len(),
                            dto.warnings[0]
                        ));
                    }
                }
            }
            "benchmark" => {
                self.benchmark_running = false;
                if let Ok(dto) = serde_json::from_value::<BenchmarkDto>(data) {
                    self.set_toast(format!(
                        "Benchmark xong: RTF = {:.3} → {}",
                        dto.rtf, dto.recommend
                    ));
                    self.last_benchmark = Some(dto);
                }
            }
            _ => {}
        }
    }

    fn poll_download(&mut self) {
        let mut finished_clear = false;
        let mut toast_msg: Option<String> = None;

        if let Some(dl) = &mut self.active_download {
            while let Ok(ev) = dl.rx.try_recv() {
                match ev {
                    DownloadEvent::Progress { downloaded, total } => {
                        dl.downloaded = downloaded;
                        dl.total = total;
                    }
                    DownloadEvent::Verifying => {
                        dl.verifying = true;
                    }
                    DownloadEvent::Finished {
                        model_name,
                        path,
                        sha256,
                    } => {
                        toast_msg = Some(format!(
                            "Tải thành công {model_name} tại {} (SHA-256 hợp lệ: {}...)",
                            path.display(),
                            &sha256[..12.min(sha256.len())]
                        ));
                        finished_clear = true;
                    }
                    DownloadEvent::Cancelled { model_name } => {
                        toast_msg = Some(format!(
                            "Đã tạm dừng tải {model_name} (có thể bấm Tải lại để tiếp tục)."
                        ));
                        finished_clear = true;
                    }
                    DownloadEvent::Error {
                        model_name,
                        message,
                    } => {
                        toast_msg = Some(format!("Lỗi tải {model_name}: {message}"));
                        finished_clear = true;
                    }
                }
            }
        }
        if finished_clear {
            self.active_download = None;
            self.refresh_installed_whisper_models();
        }
        if let Some(msg) = toast_msg {
            self.set_toast(msg);
        }
    }

    fn update_mic_subscription_and_calibration(&mut self) {
        if self.page != self.prev_page {
            if self.page == SettingsPage::Audio && !self.mic_subscribed && self.ipc.is_connected() {
                let _ = self
                    .ipc
                    .send(IpcCommand::SubscribeMicLevel { enabled: true });
                self.mic_subscribed = true;
            } else if self.page != SettingsPage::Audio && self.mic_subscribed {
                let _ = self
                    .ipc
                    .send(IpcCommand::SubscribeMicLevel { enabled: false });
                self.mic_subscribed = false;
            }
            self.prev_page = self.page;
        }

        if let Some(cal) = &self.calibration
            && cal.started_at.elapsed() >= Duration::from_secs(3)
        {
            let avg = if cal.samples.is_empty() {
                0.02
            } else {
                cal.samples.iter().sum::<f32>() / cal.samples.len() as f32
            };
            // Tiếng ồn nền cao hơn -> giảm nhẹ độ nhạy để tránh bật VAD nhầm.
            let recommended = (85.0 - avg * 420.0).clamp(25.0, 90.0).round() as u8;
            self.settings.audio.vad_sensitivity = recommended;
            self.dirty = true;
            let _ = self.ipc.send(IpcCommand::SetVadSensitivity {
                sensitivity: recommended,
            });
            self.calibration = None;
            self.set_toast(format!(
                "Hiệu chỉnh xong (ồn nền RMS={avg:.4}) → đặt độ nhạy VAD = {recommended}."
            ));
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();

        if let Some(deadline) = self.exit_deadline
            && Instant::now() >= deadline
        {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            return;
        }
        if self.exit_deadline.is_some() || self.calibration.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }

        apply_theme(&ctx, self.theme, self.ui_scale);
        self.poll_ipc(&ctx);
        self.poll_download();
        self.update_checker.poll();
        self.update_mic_subscription_and_calibration();

        let p = self.palette();
        // Vẽ nền dải màu mềm (ambient subtle gradient) cho Liquid Glass phía sau toàn cửa sổ.
        paint_ambient_backdrop(&ctx, ui.max_rect(), p);

        // Thanh trên cùng (Floating Glass Top Bar)
        let top_outer = if p.is_glass {
            egui::Margin {
                left: 14,
                right: 14,
                top: 10,
                bottom: 4,
            }
        } else {
            egui::Margin::ZERO
        };
        let top_resp = egui::Panel::top("vocalis_top_bar")
            .frame(
                egui::Frame::new()
                    .fill(p.rail_bg)
                    .stroke(egui::Stroke::new(
                        if p.is_high_contrast { 2.0 } else { 1.0 },
                        p.outline_subtle,
                    ))
                    .corner_radius(if p.is_glass {
                        egui::CornerRadius::same(20)
                    } else {
                        egui::CornerRadius::ZERO
                    })
                    .shadow(p.pill_shadow())
                    .outer_margin(top_outer)
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new("Vocalis")
                            .size(20.0)
                            .strong()
                            .color(p.primary),
                    );
                    ui.label(
                        egui::RichText::new("Cài đặt")
                            .size(18.0)
                            .color(p.text_primary),
                    );
                    ui.add_space(6.0);

                    if self.ipc.is_connected() {
                        let txt = if let Some(st) = &self.engine_status {
                            format!(
                                "● Đã kết nối · {:?} · {}",
                                st.mode,
                                st.ui_language.as_code().to_uppercase()
                            )
                        } else {
                            "● Đã kết nối Engine".to_string()
                        };
                        m3_chip(ui, p, &txt, ChipTone::Success);
                    } else {
                        m3_chip(
                            ui,
                            p,
                            "○ Ngoại tuyến — vocalis.exe chưa chạy",
                            ChipTone::Neutral,
                        );
                    }

                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if m3_outlined_button(ui, p, "Đóng").clicked() {
                            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                        }
                        let save_label = if self.dirty {
                            "Lưu & Áp dụng ●"
                        } else {
                            "Lưu & Áp dụng"
                        };
                        if m3_primary_button(ui, p, save_label).clicked() {
                            self.save_all();
                        }
                    });
                });
            });
        if p.is_glass {
            let r = top_resp.response.rect.shrink2(egui::vec2(14.0, 0.0));
            paint_glass_specular(
                ui.painter(),
                egui::Rect::from_min_max(
                    egui::pos2(r.left(), r.top() + 10.0),
                    egui::pos2(r.right(), r.bottom() - 4.0),
                ),
                20.0,
                p,
            );
        }

        // Thanh thông báo trạng thái dưới cùng (Floating Glass Footer)
        let bot_outer = if p.is_glass {
            egui::Margin {
                left: 14,
                right: 14,
                top: 4,
                bottom: 10,
            }
        } else {
            egui::Margin::ZERO
        };
        egui::Panel::bottom("vocalis_bottom_bar")
            .frame(
                egui::Frame::new()
                    .fill(p.rail_bg)
                    .stroke(egui::Stroke::new(
                        if p.is_high_contrast { 2.0 } else { 1.0 },
                        p.outline_subtle,
                    ))
                    .corner_radius(if p.is_glass {
                        egui::CornerRadius::same(18)
                    } else {
                        egui::CornerRadius::ZERO
                    })
                    .shadow(p.pill_shadow())
                    .outer_margin(bot_outer)
                    .inner_margin(egui::Margin::symmetric(20, 10)),
            )
            .show(ui, |ui| {
                let (msg, is_toast) = match &self.toast {
                    Some((text, until)) if Instant::now() < *until => (text.as_str(), true),
                    _ => (
                        "Sẵn sàng · Hỗ trợ điều khiển 100% bằng giọng nói, Mouse Grid và Narrator (AccessKit).",
                        false,
                    ),
                };
                ui.label(
                    egui::RichText::new(msg)
                        .size(13.0)
                        .color(if is_toast { p.primary } else { p.text_secondary }),
                );
            });

        // Thanh điều hướng bên trái (Floating Glass Sidebar / Navigation Rail dạng pill nổi)
        let nav_outer = if p.is_glass {
            egui::Margin {
                left: 14,
                right: 6,
                top: 8,
                bottom: 8,
            }
        } else {
            egui::Margin::ZERO
        };
        let nav_resp = egui::Panel::left("vocalis_nav_panel")
            .default_size(if p.is_glass { 258.0 } else { 240.0 })
            .resizable(false)
            .frame(
                egui::Frame::new()
                    .fill(p.rail_bg)
                    .stroke(egui::Stroke::new(
                        if p.is_high_contrast { 2.0 } else { 1.0 },
                        p.outline_subtle,
                    ))
                    .corner_radius(if p.is_glass {
                        egui::CornerRadius::same(22)
                    } else {
                        egui::CornerRadius::ZERO
                    })
                    .shadow(p.card_shadow())
                    .outer_margin(nav_outer)
                    .inner_margin(egui::Margin::symmetric(12, 16)),
            )
            .show(ui, |ui| {
                ui.label(
                    egui::RichText::new("DANH MỤC")
                        .size(11.5)
                        .strong()
                        .color(p.text_secondary),
                );
                ui.add_space(8.0);
                for page in SettingsPage::ALL {
                    let selected = self.page == *page;
                    if m3_nav_item(ui, p, page.icon(), page.label(), selected).clicked() {
                        self.page = *page;
                    }
                    ui.add_space(4.0);
                }
            });
        if p.is_glass {
            let nr = nav_resp.response.rect;
            paint_glass_specular(
                ui.painter(),
                egui::Rect::from_min_max(
                    egui::pos2(nr.left() + 14.0, nr.top() + 8.0),
                    egui::pos2(nr.right() - 6.0, nr.bottom() - 8.0),
                ),
                22.0,
                p,
            );
        }

        // Nội dung trang trung tâm (trong suốt khi Liquid Glass để lộ dải màu ambient phía sau Glass Cards)
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(if p.is_glass {
                        egui::Color32::TRANSPARENT
                    } else {
                        p.canvas
                    })
                    .inner_margin(egui::Margin::symmetric(20, 14)),
            )
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| match self.page {
                    SettingsPage::General => pages::general::show(self, ui),
                    SettingsPage::Audio => pages::audio::show(self, ui),
                    SettingsPage::Language => pages::language::show(self, ui),
                    SettingsPage::Commands => pages::commands::show(self, ui),
                    SettingsPage::Models => pages::models::show(self, ui, &ctx),
                    SettingsPage::Accessibility => pages::accessibility::show(self, ui),
                    SettingsPage::About => pages::about::show(self, ui),
                });
            });

        self.update_checker
            .show_popup_if_ready(&ctx, p, self.active_download.is_some());
        self.update_checker.show_details_window(&ctx, p);
    }
}

fn load_settings_or_default(paths: &VocalisPaths) -> Settings {
    let p = paths.settings_file();
    match fs::read_to_string(&p) {
        Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
            warn!(error = %e, path = %p.display(), "Invalid settings.toml; loading defaults");
            Settings::default()
        }),
        Err(_) => Settings::default(),
    }
}

fn load_user_commands_or_default(paths: &VocalisPaths) -> CommandsFile {
    let p = paths.commands_file();
    match fs::read_to_string(&p) {
        Ok(text) => toml::from_str(&text).unwrap_or_else(|e| {
            warn!(error = %e, path = %p.display(), "Invalid commands.toml; loading empty overrides");
            CommandsFile::default()
        }),
        Err(_) => CommandsFile::default(),
    }
}

fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("toml.tmp");
    fs::write(&tmp, content)?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&tmp, path)
}

fn split_csv(s: &str) -> Vec<String> {
    s.split(',')
        .map(str::trim)
        .filter(|v| !v.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}
