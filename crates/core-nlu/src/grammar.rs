use std::collections::{BTreeMap, BTreeSet};

use core_common::{ActionSpec, CommandDef, Lang, ModeSummary, SlotKind};

use crate::normalize::normalize_text;
use crate::slots::{extract_slot_names, number_to_words};

/// Cảnh báo / lỗi phát hiện khi kiểm tra bộ lệnh `commands.toml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationIssue {
    DuplicateId {
        id: String,
    },
    DuplicatePhraseInMode {
        mode: String,
        lang: Lang,
        phrase: String,
        first_id: String,
        second_id: String,
    },
    UndeclaredSlot {
        command_id: String,
        phrase: String,
        slot: String,
    },
    InvalidKeyCombo {
        command_id: String,
        combo: String,
    },
    OutOfVocabularyWord {
        command_id: String,
        lang: Lang,
        phrase: String,
        word: String,
    },
}

/// Tên chế độ trong `commands.toml` tương ứng `ModeSummary`.
#[must_use]
pub const fn mode_key(mode: ModeSummary) -> &'static str {
    match mode {
        ModeSummary::Sleeping => "sleeping",
        ModeSummary::Command => "command",
        ModeSummary::Dictation => "dictation",
        ModeSummary::Grid => "grid",
        ModeSummary::Confirm => "confirm",
        ModeSummary::Paused => "paused",
    }
}

/// Mở rộng tất cả slot `{slot}` của một mẫu câu thành danh sách chuỗi chuẩn hóa cho Vosk grammar.
#[must_use]
pub fn expand_phrase_templates(cmd: &CommandDef, phrase: &str, lang: Lang) -> Vec<String> {
    let slot_names = extract_slot_names(phrase);
    if slot_names.is_empty() {
        let norm = normalize_text(phrase);
        return if norm.is_empty() {
            Vec::new()
        } else {
            vec![norm]
        };
    }

    let mut current = vec![phrase.to_string()];
    for slot_name in slot_names {
        let Some(slot_def) = cmd.slots.get(&slot_name) else {
            continue;
        };
        let placeholder = format!("{{{slot_name}}}");
        let mut next = Vec::new();
        match slot_def.kind {
            SlotKind::Number => {
                let lo = slot_def.min.min(slot_def.max);
                let hi = slot_def.max.max(slot_def.min).min(lo + 100);
                for tmpl in &current {
                    for val in lo..=hi {
                        for word_form in number_to_words(lang, val) {
                            next.push(tmpl.replace(&placeholder, &word_form));
                        }
                    }
                }
            }
        }
        current = next;
    }

    current
        .into_iter()
        .map(|s| normalize_text(&s))
        .filter(|s| !s.is_empty())
        .collect()
}

/// Sinh danh sách grammar Vosk (đã sắp xếp, loại trùng và kèm `"[unk]"`) cho một `(lang, mode)`.
/// Ở `ModeSummary::Sleeping`, chỉ sinh từ danh sách `wake_words`.
#[must_use]
pub fn generate_grammar_for_mode(
    commands: &[CommandDef],
    wake_words: &[String],
    lang: Lang,
    mode: ModeSummary,
) -> Vec<String> {
    let mut set = BTreeSet::new();

    if mode == ModeSummary::Paused {
        return Vec::new();
    }

    if mode == ModeSummary::Sleeping {
        for w in wake_words {
            let norm = normalize_text(w);
            if norm.is_empty() {
                continue;
            }
            // Không nạp cụm có dấu tiếng Việt vào recognizer tiếng Anh (tránh cảnh báo OOV giả).
            if lang == Lang::En && !norm.is_ascii() {
                continue;
            }
            set.insert(norm);
        }
        let mut out: Vec<String> = set.into_iter().collect();
        out.push("[unk]".to_string());
        return out;
    }

    let key = mode_key(mode);
    for cmd in commands {
        if cmd.disabled || !cmd.modes.iter().any(|m| m.eq_ignore_ascii_case(key)) {
            continue;
        }

        for phrase in cmd.phrases.for_lang(lang) {
            for expanded in expand_phrase_templates(cmd, phrase, lang) {
                set.insert(expanded);
            }
        }

        for alias in &cmd.aliases {
            for expanded in expand_phrase_templates(cmd, alias, lang) {
                set.insert(expanded);
            }
        }
    }

    let mut out: Vec<String> = set.into_iter().collect();
    out.push("[unk]".to_string());
    out
}

/// Kiểm tra hợp lệ danh sách lệnh: `id` trùng, phrase trùng trong cùng `mode`,
/// slot chưa khai báo, combo phím không hợp lệ, và từ OOV qua `has_word_fn(lang, word)`.
#[must_use]
pub fn validate_commands<F>(
    commands: &[CommandDef],
    mut has_word_fn: Option<F>,
) -> Vec<ValidationIssue>
where
    F: FnMut(Lang, &str) -> bool,
{
    let mut issues = Vec::new();
    let mut seen_ids = BTreeSet::new();
    let mut phrase_owner: BTreeMap<(String, Lang, String), String> = BTreeMap::new();

    for cmd in commands {
        if !seen_ids.insert(cmd.id.clone()) {
            issues.push(ValidationIssue::DuplicateId { id: cmd.id.clone() });
        }

        // Kiểm tra combo phím trong action (đệ quy trong sequence).
        validate_action_combos(&cmd.id, &cmd.action, &mut issues);

        if cmd.disabled {
            continue;
        }

        for lang in [Lang::Vi, Lang::En] {
            let all_phrases = cmd.phrases.for_lang(lang).iter().chain(cmd.aliases.iter());

            for phrase in all_phrases {
                for slot in extract_slot_names(phrase) {
                    if !cmd.slots.contains_key(&slot) {
                        issues.push(ValidationIssue::UndeclaredSlot {
                            command_id: cmd.id.clone(),
                            phrase: phrase.clone(),
                            slot,
                        });
                    }
                }

                let expanded_list = expand_phrase_templates(cmd, phrase, lang);
                for expanded in expanded_list {
                    // Kiểm tra từ OOV
                    if let Some(ref mut checker) = has_word_fn {
                        for word in expanded.split_whitespace() {
                            if !checker(lang, word) {
                                issues.push(ValidationIssue::OutOfVocabularyWord {
                                    command_id: cmd.id.clone(),
                                    lang,
                                    phrase: phrase.clone(),
                                    word: word.to_string(),
                                });
                            }
                        }
                    }

                    // Kiểm tra trùng cụm từ trong cùng mode
                    for mode in &cmd.modes {
                        let key = (mode.to_lowercase(), lang, expanded.clone());
                        if let Some(first_id) = phrase_owner.get(&key) {
                            if first_id != &cmd.id {
                                issues.push(ValidationIssue::DuplicatePhraseInMode {
                                    mode: mode.clone(),
                                    lang,
                                    phrase: expanded.clone(),
                                    first_id: first_id.clone(),
                                    second_id: cmd.id.clone(),
                                });
                            }
                        } else {
                            phrase_owner.insert(key, cmd.id.clone());
                        }
                    }
                }
            }
        }
    }

    issues
}

fn validate_action_combos(cmd_id: &str, action: &ActionSpec, issues: &mut Vec<ValidationIssue>) {
    match action {
        ActionSpec::Key { combo, .. } => {
            if !is_valid_key_combo(combo) {
                issues.push(ValidationIssue::InvalidKeyCombo {
                    command_id: cmd_id.to_string(),
                    combo: combo.clone(),
                });
            }
        }
        ActionSpec::KeyHold { key } | ActionSpec::KeyRelease { key } => {
            if !is_valid_key_token(key) {
                issues.push(ValidationIssue::InvalidKeyCombo {
                    command_id: cmd_id.to_string(),
                    combo: key.clone(),
                });
            }
        }
        ActionSpec::Sequence { steps } => {
            for step in steps {
                validate_action_combos(cmd_id, step, issues);
            }
        }
        _ => {}
    }
}

/// Kiểm tra cú pháp chuỗi combo phím (vd `"Ctrl+Shift+S"`, `"Alt+F4"`, `"Win+D"`).
#[must_use]
pub fn is_valid_key_combo(combo: &str) -> bool {
    let parts: Vec<&str> = combo
        .split('+')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        return false;
    }
    parts.iter().all(|p| is_valid_key_token(p))
}

#[must_use]
pub fn is_valid_key_token(token: &str) -> bool {
    let up = token.trim().to_ascii_uppercase();
    if up.len() == 1 {
        let b = up.as_bytes()[0];
        return b.is_ascii_alphanumeric();
    }
    if let Some(num) = up.strip_prefix('F')
        && let Ok(n) = num.parse::<u8>()
        && (1..=24).contains(&n)
    {
        return true;
    }
    matches!(
        up.as_str(),
        "CTRL"
            | "CONTROL"
            | "ALT"
            | "SHIFT"
            | "WIN"
            | "LWIN"
            | "RWIN"
            | "ENTER"
            | "RETURN"
            | "BACKSPACE"
            | "BS"
            | "TAB"
            | "ESC"
            | "ESCAPE"
            | "SPACE"
            | "DELETE"
            | "DEL"
            | "INSERT"
            | "INS"
            | "HOME"
            | "END"
            | "PAGEUP"
            | "PGUP"
            | "PAGEDOWN"
            | "PGDN"
            | "UP"
            | "DOWN"
            | "LEFT"
            | "RIGHT"
            | "PRINTSCREEN"
            | "PRTSC"
            | "CAPSLOCK"
            | "VOLUMEUP"
            | "VOLUMEDOWN"
            | "VOLUMEMUTE"
            | "MEDIANEXT"
            | "MEDIAPREV"
            | "MEDIASTOP"
            | "MEDIAPLAYPAUSE"
    )
}
