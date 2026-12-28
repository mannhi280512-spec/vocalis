use std::path::{Path, PathBuf};

use directories::BaseDirs;

use crate::error::CommonError;

/// Tập đường dẫn chuẩn của Vocalis trên hệ thống.
#[derive(Debug, Clone)]
pub struct VocalisPaths {
    /// `%APPDATA%\Vocalis`
    pub config_dir: PathBuf,
    /// `%LOCALAPPDATA%\Vocalis`
    pub data_local_dir: PathBuf,
}

impl VocalisPaths {
    /// Xác định các đường dẫn chuẩn theo OS (`%APPDATA%\Vocalis` và `%LOCALAPPDATA%\Vocalis`).
    pub fn discover() -> Result<Self, CommonError> {
        let base = BaseDirs::new().ok_or(CommonError::NoStandardDirs)?;
        Ok(Self {
            config_dir: base.config_dir().join("Vocalis"),
            data_local_dir: base.data_local_dir().join("Vocalis"),
        })
    }

    #[must_use]
    pub fn settings_file(&self) -> PathBuf {
        self.config_dir.join("settings.toml")
    }

    #[must_use]
    pub fn commands_file(&self) -> PathBuf {
        self.config_dir.join("commands.toml")
    }

    #[must_use]
    pub fn hallucinations_file(&self) -> PathBuf {
        self.config_dir.join("hallucinations.toml")
    }

    #[must_use]
    pub fn logs_dir(&self) -> PathBuf {
        self.data_local_dir.join("logs")
    }

    #[must_use]
    pub fn models_dir(&self) -> PathBuf {
        self.data_local_dir.join("models")
    }

    #[must_use]
    pub fn vosk_models_dir(&self) -> PathBuf {
        self.models_dir().join("vosk")
    }

    #[must_use]
    pub fn whisper_models_dir(&self) -> PathBuf {
        self.models_dir().join("whisper")
    }

    /// Tạo sẵn các thư mục cấu hình, log và model nếu chưa tồn tại.
    pub fn ensure_dirs(&self) -> Result<(), CommonError> {
        for dir in [
            &self.config_dir,
            &self.logs_dir(),
            &self.vosk_models_dir(),
            &self.whisper_models_dir(),
        ] {
            std::fs::create_dir_all(dir).map_err(|source| CommonError::Io {
                path: dir.clone(),
                source,
            })?;
        }
        Ok(())
    }

    /// Tìm đường dẫn một model theo thứ tự: thư mục cài đặt người dùng → thư mục `models/` cục bộ (dev).
    #[must_use]
    pub fn resolve_model_path(&self, kind_subdir: &str, name: &str) -> Option<PathBuf> {
        let installed = self.models_dir().join(kind_subdir).join(name);
        if installed.exists() {
            return Some(installed);
        }
        let dev_cwd = Path::new("models").join(kind_subdir).join(name);
        if dev_cwd.exists() {
            return Some(dev_cwd);
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            let beside_exe = exe_dir.join("models").join(kind_subdir).join(name);
            if beside_exe.exists() {
                return Some(beside_exe);
            }
        }
        None
    }
}
