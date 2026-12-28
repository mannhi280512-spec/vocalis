#![forbid(unsafe_code)]

//! Logic thuần không phụ thuộc Win32/audio/STT: chuẩn hóa văn bản, parse số vi/en,
//! sinh grammar Vosk, matcher và hậu xử lý dictation.

pub mod normalize;
pub mod numbers_en;
pub mod numbers_vi;

use thiserror::Error;

/// Lỗi NLU dùng chung.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NluError {
    #[error("Không thể parse số từ chuỗi: {0}")]
    InvalidNumber(String),
}

pub use normalize::normalize_text;
pub use numbers_en::parse_number_en;
pub use numbers_vi::parse_number_vi;
