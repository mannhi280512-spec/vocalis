#![forbid(unsafe_code)]

//! Logic thuần không phụ thuộc Win32/audio/STT: chuẩn hóa văn bản, parse số vi/en,
//! sinh grammar Vosk, matcher, kiểm tra hợp lệ lệnh và hậu xử lý dictation.

pub mod dictation_post;
pub mod grammar;
pub mod matcher;
pub mod normalize;
pub mod numbers_en;
pub mod numbers_vi;
pub mod slots;

use thiserror::Error;

/// Lỗi NLU dùng chung.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum NluError {
    #[error("Không thể parse số từ chuỗi: {0}")]
    InvalidNumber(String),
}

pub use dictation_post::{DictationOutput, DictationPostProcessor};
pub use grammar::{
    ValidationIssue, expand_phrase_templates, generate_grammar_for_mode, is_valid_key_combo,
    mode_key, validate_commands,
};
pub use matcher::{CommandMatch, CommandMatcher, MatchKind};
pub use normalize::normalize_text;
pub use numbers_en::parse_number_en;
pub use numbers_vi::parse_number_vi;
pub use slots::{extract_slot_names, number_to_words, number_to_words_en, number_to_words_vi};
