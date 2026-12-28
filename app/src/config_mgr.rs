use std::path::Path;
use std::time::Duration;

use core_common::{
    CommandDef, CommandsFile, CommonError, Lang, Settings, VocalisPaths, backup_broken_file,
};
use core_nlu::{ValidationIssue, validate_commands};
use core_stt::HallucinationConfig;
use crossbeam_channel::Sender;
use notify::RecursiveMode;
use notify_debouncer_mini::{DebounceEventResult, DebouncedEventBatch, new_debouncer};
use tracing::{info, warn};

pub const DEFAULT_SETTINGS_TOML: &str = include_str!("../../assets/settings.default.toml");
pub const DEFAULT_COMMANDS_TOML: &str = include_str!("../../assets/commands.default.toml");
pub const DEFAULT_HALLUCINATIONS_TOML: &str =
    include_str!("../../assets/hallucinations.default.toml");

/// Bộ cấu hình đầy đủ đã nạp và kiểm tra hợp lệ.
#[derive(Debug, Clone)]
pub struct ConfigBundle {
    pub settings: Settings,
    pub commands: Vec<CommandDef>,
    pub hallucinations: HallucinationConfig,
    pub issues: Vec<ValidationIssue>,
}

/// Format lỗi cú pháp TOML kèm số dòng & cột rõ ràng cho người dùng.
#[must_use]
pub fn format_toml_error(content: &str, err: &toml::de::Error) -> String {
    if let Some(span) = err.span() {
        let prefix = &content[..span.start.min(content.len())];
        let line = prefix.bytes().filter(|&b| b == b'\n').count() + 1;
        let col = prefix
            .rsplit_once('\n')
            .map_or(prefix.chars().count() + 1, |(_, tail)| {
                tail.chars().count() + 1
            });
        format!("dòng {line}, cột {col}: {}", err.message())
    } else {
        err.message().to_string()
    }
}

/// Đảm bảo các file cấu hình mặc định tồn tại trong `%APPDATA%\Vocalis\`.
pub fn ensure_default_files(paths: &VocalisPaths) -> Result<(), CommonError> {
    paths.ensure_dirs()?;
    if !paths.settings_file().exists() {
        std::fs::write(paths.settings_file(), DEFAULT_SETTINGS_TOML).map_err(|source| {
            CommonError::Io {
                path: paths.settings_file(),
                source,
            }
        })?;
    }
    if !paths.commands_file().exists() {
        let starter = "# Thêm hoặc ghi đè lệnh giọng nói của riêng bạn tại đây (xem commands.default.toml).\nschema_version = 1\n";
        std::fs::write(paths.commands_file(), starter).map_err(|source| CommonError::Io {
            path: paths.commands_file(),
            source,
        })?;
    }
    if !paths.hallucinations_file().exists() {
        std::fs::write(paths.hallucinations_file(), DEFAULT_HALLUCINATIONS_TOML).map_err(
            |source| CommonError::Io {
                path: paths.hallucinations_file(),
                source,
            },
        )?;
    }
    Ok(())
}

/// Nạp cấu hình lần đầu: nếu file trên đĩa hỏng, tự backup thành `*.broken-<ts>.toml` và tạo lại mặc định (mục 5.8).
pub fn load_initial_or_recover(paths: &VocalisPaths) -> ConfigBundle {
    let _ = ensure_default_files(paths);
    match try_load_bundle(paths) {
        Ok(bundle) => bundle,
        Err(err) => {
            warn!(error = %err, "Initial config corrupted; backing up and restoring defaults");
            for f in [paths.settings_file(), paths.commands_file()] {
                if f.exists()
                    && let Ok(Some(bak)) = backup_broken_file(&f)
                {
                    warn!(backup = %bak.display(), "Backed up broken config file");
                }
            }
            let _ = ensure_default_files(paths);
            try_load_bundle(paths).unwrap_or_else(|_| {
                let default_cmds = CommandsFile::parse_toml(DEFAULT_COMMANDS_TOML)
                    .map(|c| c.command)
                    .unwrap_or_default();
                ConfigBundle {
                    settings: Settings::default(),
                    commands: default_cmds,
                    hallucinations: HallucinationConfig::default(),
                    issues: Vec::new(),
                }
            })
        }
    }
}

/// Nạp & kiểm tra cấu hình (dùng cho hot-reload: nếu lỗi trả về chuỗi mô tả kèm dòng/cột để giữ cấu hình cũ).
pub fn try_load_bundle(paths: &VocalisPaths) -> Result<ConfigBundle, String> {
    let settings_path = paths.settings_file();
    let settings = if settings_path.exists() {
        let content = std::fs::read_to_string(&settings_path)
            .map_err(|e| format!("Không đọc được {}: {e}", settings_path.display()))?;
        toml::from_str::<Settings>(&content).map_err(|e| {
            format!(
                "Lỗi cú pháp settings.toml ({})",
                format_toml_error(&content, &e)
            )
        })?
    } else {
        Settings::default()
    };

    let default_cmds = CommandsFile::parse_toml(DEFAULT_COMMANDS_TOML)
        .map_err(|e| format!("Lỗi nội bộ commands.default.toml: {e}"))?;

    let user_path = paths.commands_file();
    let user_cmds = if user_path.exists() {
        let content = std::fs::read_to_string(&user_path)
            .map_err(|e| format!("Không đọc được {}: {e}", user_path.display()))?;
        toml::from_str::<CommandsFile>(&content).map_err(|e| {
            format!(
                "Lỗi cú pháp commands.toml ({})",
                format_toml_error(&content, &e)
            )
        })?
    } else {
        CommandsFile::default()
    };

    let merged = CommandsFile::merge(&default_cmds, &user_cmds);
    let issues = validate_commands(&merged, None::<fn(Lang, &str) -> bool>);
    let hallucinations = HallucinationConfig::load_or_default(&paths.hallucinations_file());

    Ok(ConfigBundle {
        settings,
        commands: merged,
        hallucinations,
        issues,
    })
}

/// Bật watcher `notify` (debounce 300 ms theo ADR-06) trên thư mục `%APPDATA%\Vocalis\`.
pub fn start_config_watcher(
    config_dir: &Path,
    reload_tx: Sender<()>,
) -> Option<notify_debouncer_mini::Debouncer<notify::RecommendedWatcher>> {
    let mut debouncer = new_debouncer(
        Duration::from_millis(300),
        move |res: DebounceEventResult| match res {
            Ok(DebouncedEventBatch::Events(events)) => {
                let toml_changed = events.iter().any(|ev| {
                    ev.path
                        .extension()
                        .and_then(|e| e.to_str())
                        .is_some_and(|ext| ext.eq_ignore_ascii_case("toml"))
                });
                if toml_changed {
                    let _ = reload_tx.try_send(());
                }
            }
            Ok(DebouncedEventBatch::Rescan) => {
                let _ = reload_tx.try_send(());
            }
            Ok(_) => {}
            Err(err) => {
                warn!(error = %err, "Config watcher error");
            }
        },
    )
    .ok()?;

    if let Err(err) = debouncer
        .watcher()
        .watch(config_dir, RecursiveMode::NonRecursive)
    {
        warn!(error = %err, dir = %config_dir.display(), "Failed to watch config directory");
        return None;
    }
    info!(dir = %config_dir.display(), "Started TOML hot-reload watcher (300 ms debounce)");
    Some(debouncer)
}
