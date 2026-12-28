use std::collections::BTreeMap;

use core_common::{CommandDef, Lang, ModeSummary, SlotKind};
use strsim::normalized_levenshtein;

use crate::grammar::mode_key;
use crate::normalize::normalize_text;
use crate::numbers_en::parse_number_en;
use crate::numbers_vi::parse_number_vi;
use crate::slots::extract_slot_names;

/// Cách thức một lệnh được khớp.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchKind {
    Exact,
    Alias,
    Fuzzy,
}

/// Kết quả khớp một lệnh kèm giá trị slot đã trích xuất.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandMatch<'a> {
    pub command: &'a CommandDef,
    pub slots: BTreeMap<String, i64>,
    pub kind: MatchKind,
    pub similarity: f64,
}

/// Bộ so khớp câu nói vào `CommandDef` theo thứ tự:
/// 1. Exact (`phrases.<lang>`)
/// 2. Alias (`aliases`)
/// 3. Fuzzy (`normalized_levenshtein >= fuzzy_threshold`) — **KHÔNG BAO GIỜ** áp dụng cho lệnh `dangerous = true` (ADR-12).
#[derive(Debug, Clone)]
pub struct CommandMatcher {
    commands: Vec<CommandDef>,
    fuzzy_threshold: f64,
}

impl CommandMatcher {
    #[must_use]
    pub fn new(commands: Vec<CommandDef>, fuzzy_threshold: f32) -> Self {
        Self {
            commands,
            fuzzy_threshold: f64::from(fuzzy_threshold.clamp(0.5, 1.0)),
        }
    }

    #[must_use]
    pub fn commands(&self) -> &[CommandDef] {
        &self.commands
    }

    #[must_use]
    pub fn find_by_id(&self, id: &str) -> Option<&CommandDef> {
        self.commands.iter().find(|c| c.id == id)
    }

    /// Khớp văn bản nhận dạng trong `(lang, mode)`.
    #[must_use]
    pub fn match_text(
        &self,
        lang: Lang,
        mode: ModeSummary,
        raw_text: &str,
    ) -> Option<CommandMatch<'_>> {
        let input = normalize_text(raw_text);
        if input.is_empty() {
            return None;
        }
        let mkey = mode_key(mode);

        // Bước 1: Exact trên phrases của ngôn ngữ hiện tại.
        for cmd in &self.commands {
            if cmd.disabled || !cmd.modes.iter().any(|m| m.eq_ignore_ascii_case(mkey)) {
                continue;
            }
            for tmpl in cmd.phrases.for_lang(lang) {
                if let Some(slots) = match_template(cmd, tmpl, &input, lang) {
                    return Some(CommandMatch {
                        command: cmd,
                        slots,
                        kind: MatchKind::Exact,
                        similarity: 1.0,
                    });
                }
            }
        }

        // Bước 2: Exact trên aliases người dùng (mọi ngôn ngữ).
        for cmd in &self.commands {
            if cmd.disabled || !cmd.modes.iter().any(|m| m.eq_ignore_ascii_case(mkey)) {
                continue;
            }
            for alias in &cmd.aliases {
                if let Some(slots) = match_template(cmd, alias, &input, lang) {
                    return Some(CommandMatch {
                        command: cmd,
                        slots,
                        kind: MatchKind::Alias,
                        similarity: 1.0,
                    });
                }
            }
        }

        // Bước 3: Fuzzy (chỉ cho lệnh KHÔNG dangerous và KHÔNG chứa slot — tránh nhận nhầm số/lệnh nguy hiểm).
        let mut best_fuzzy: Option<CommandMatch<'_>> = None;
        for cmd in &self.commands {
            if cmd.disabled
                || cmd.dangerous
                || !cmd.modes.iter().any(|m| m.eq_ignore_ascii_case(mkey))
            {
                continue;
            }

            let candidates = cmd.phrases.for_lang(lang).iter().chain(cmd.aliases.iter());

            for tmpl in candidates {
                if !extract_slot_names(tmpl).is_empty() {
                    continue;
                }
                let norm_tmpl = normalize_text(tmpl);
                if norm_tmpl.is_empty() {
                    continue;
                }
                let sim = normalized_levenshtein(&input, &norm_tmpl);
                if sim >= self.fuzzy_threshold
                    && best_fuzzy.as_ref().is_none_or(|b| sim > b.similarity)
                {
                    let mut defaults = BTreeMap::new();
                    for (k, def) in &cmd.slots {
                        defaults.insert(k.clone(), def.default);
                    }
                    best_fuzzy = Some(CommandMatch {
                        command: cmd,
                        slots: defaults,
                        kind: MatchKind::Fuzzy,
                        similarity: sim,
                    });
                }
            }
        }

        best_fuzzy
    }
}

fn match_template(
    cmd: &CommandDef,
    template: &str,
    normalized_input: &str,
    lang: Lang,
) -> Option<BTreeMap<String, i64>> {
    let slot_names = extract_slot_names(template);
    let mut slots = BTreeMap::new();
    for (k, def) in &cmd.slots {
        slots.insert(k.clone(), def.default);
    }

    if slot_names.is_empty() {
        let norm_tmpl = normalize_text(template);
        return (norm_tmpl == normalized_input).then_some(slots);
    }

    // Hỗ trợ 1 slot `{name}` (mọi lệnh built-in đều có 0 hoặc 1 slot số).
    if slot_names.len() != 1 {
        return None;
    }
    let slot_name = &slot_names[0];
    let slot_def = cmd.slots.get(slot_name)?;
    let placeholder = format!("{{{slot_name}}}");
    let (raw_prefix, raw_suffix) = template.split_once(&placeholder)?;

    let prefix = normalize_text(raw_prefix);
    let suffix = normalize_text(raw_suffix);

    let after_prefix = if prefix.is_empty() {
        normalized_input
    } else {
        normalized_input
            .strip_prefix(prefix.as_str())?
            .strip_prefix(' ')?
    };

    let slot_raw = if suffix.is_empty() {
        after_prefix.trim()
    } else {
        after_prefix
            .strip_suffix(suffix.as_str())?
            .strip_suffix(' ')?
            .trim()
    };

    if slot_raw.is_empty() {
        return None;
    }

    match slot_def.kind {
        SlotKind::Number => {
            let parsed = match lang {
                Lang::Vi => parse_number_vi(slot_raw).or_else(|| parse_number_en(slot_raw)),
                Lang::En => parse_number_en(slot_raw).or_else(|| parse_number_vi(slot_raw)),
            }?;
            if parsed < slot_def.min || parsed > slot_def.max {
                return None;
            }
            slots.insert(slot_name.clone(), parsed);
            Some(slots)
        }
    }
}

#[cfg(test)]
mod tests {
    use core_common::CommandsFile;

    use super::*;

    const DEFAULT_COMMANDS: &str = include_str!("../../../assets/commands.default.toml");

    fn load_matcher() -> CommandMatcher {
        let file = CommandsFile::parse_toml(DEFAULT_COMMANDS).expect("parse default commands");
        CommandMatcher::new(file.command, 0.85)
    }

    #[test]
    fn matches_exact_and_slot_numbers() {
        let matcher = load_matcher();

        let m = matcher
            .match_text(Lang::Vi, ModeSummary::Command, "cuộn xuống năm")
            .expect("should match scroll.down");
        assert_eq!(m.command.id, "scroll.down");
        assert_eq!(m.slots.get("n"), Some(&5));
        assert_eq!(m.kind, MatchKind::Exact);

        let m_def = matcher
            .match_text(Lang::Vi, ModeSummary::Command, "cuộn xuống")
            .expect("should match default amount");
        assert_eq!(m_def.slots.get("n"), Some(&3));

        let m_rep = matcher
            .match_text(Lang::En, ModeSummary::Command, "repeat four times")
            .expect("should match repeat");
        assert_eq!(m_rep.command.id, "misc.repeat");
        assert_eq!(m_rep.slots.get("n"), Some(&4));
    }

    #[test]
    fn never_fuzzy_matches_dangerous_commands_adr12() {
        let matcher = load_matcher();
        // "đóng cửa sô" gần giống "đóng cửa sổ" (similarity > 0.90) nhưng dangerous = true -> KHÔNG khớp fuzzy!
        assert!(
            matcher
                .match_text(Lang::Vi, ModeSummary::Command, "đóng cửa sô")
                .is_none()
        );
        // Khớp chính xác vẫn hoạt động
        let exact = matcher
            .match_text(Lang::Vi, ModeSummary::Command, "đóng cửa sổ")
            .expect("exact dangerous match");
        assert_eq!(exact.command.id, "window.close");
        assert!(exact.command.dangerous);
    }

    #[test]
    fn fuzzy_matches_safe_command_above_threshold() {
        let matcher = load_matcher();
        // "nhấp chuôt" (1 ký tự lệch trong 10 ký tự -> sim = 0.90 >= 0.85)
        let m = matcher
            .match_text(Lang::Vi, ModeSummary::Command, "nhấp chuôt")
            .expect("safe command should fuzzy match");
        assert_eq!(m.command.id, "mouse.click");
        assert_eq!(m.kind, MatchKind::Fuzzy);
    }
}
