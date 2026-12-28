use std::path::PathBuf;
use thiserror::Error;

/// Lỗi dùng chung trong `core-common`.
#[derive(Debug, Error)]
pub enum CommonError {
    #[error("Không xác định được thư mục cấu hình/dữ liệu người dùng")]
    NoStandardDirs,

    #[error("Lỗi đọc/ghi file {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },

    #[error("Lỗi cú pháp TOML: {0}")]
    TomlDe(#[from] toml::de::Error),

    #[error("Lỗi tuần tự hóa TOML: {0}")]
    TomlSer(#[from] toml::ser::Error),
}
