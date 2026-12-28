use std::time::{Duration, Instant};

use core_common::{BeepKind, LangChoice, ModeSummary, TargetMode};
use core_input::{Action, BuiltinCmd};

/// Thời gian chờ xác nhận lệnh nguy hiểm (5 giây theo mục 3.4 & AC Phase 2).
pub const CONFIRM_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone)]
pub struct PendingConfirm {
    pub command_id: String,
    pub action: Action,
    pub deadline: Instant,
}

#[derive(Debug, Clone)]
pub enum Mode {
    Sleeping,
    Command,
    Dictation,
    Grid,
    Confirm(PendingConfirm),
    Paused,
}

impl Mode {
    #[must_use]
    pub const fn summary(&self) -> ModeSummary {
        match self {
            Self::Sleeping => ModeSummary::Sleeping,
            Self::Command => ModeSummary::Command,
            Self::Dictation => ModeSummary::Dictation,
            Self::Grid => ModeSummary::Grid,
            Self::Confirm(_) => ModeSummary::Confirm,
            Self::Paused => ModeSummary::Paused,
        }
    }
}

/// Tác vụ đầu ra thuần do `ModeStateMachine` yêu cầu tầng orchestrator thực hiện.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SmEffect {
    Execute(Action),
    Beep(BeepKind),
    ModeChanged(ModeSummary),
    DictationLangChanged(LangChoice),
    PromptConfirm { command_id: String },
    ReleaseKeys,
    StatusMessage(String),
}

/// State machine chế độ hoạt động thuần (không phụ thuộc Win32/STT, test được độc lập).
pub struct ModeStateMachine {
    mode: Mode,
    dictation_lang: LangChoice,
    last_activity: Instant,
    command_idle_timeout: Option<Duration>,
    confirm_all_commands: bool,
}

impl ModeStateMachine {
    #[must_use]
    pub fn new(
        dictation_lang: LangChoice,
        command_idle_timeout_sec: u64,
        confirm_all_commands: bool,
        now: Instant,
    ) -> Self {
        let command_idle_timeout =
            (command_idle_timeout_sec > 0).then(|| Duration::from_secs(command_idle_timeout_sec));
        Self {
            mode: Mode::Sleeping,
            dictation_lang,
            last_activity: now,
            command_idle_timeout,
            confirm_all_commands,
        }
    }

    pub fn update_policy(
        &mut self,
        dictation_lang: LangChoice,
        command_idle_timeout_sec: u64,
        confirm_all_commands: bool,
    ) {
        self.dictation_lang = dictation_lang;
        self.command_idle_timeout =
            (command_idle_timeout_sec > 0).then(|| Duration::from_secs(command_idle_timeout_sec));
        self.confirm_all_commands = confirm_all_commands;
    }

    #[must_use]
    pub const fn mode_summary(&self) -> ModeSummary {
        self.mode.summary()
    }

    #[must_use]
    pub const fn dictation_lang(&self) -> LangChoice {
        self.dictation_lang
    }

    /// Xử lý khi nhận diện được wake word trong trạng thái `Sleeping`.
    pub fn on_wake(&mut self, now: Instant) -> Vec<SmEffect> {
        if !matches!(self.mode, Mode::Sleeping) {
            return Vec::new();
        }
        self.mode = Mode::Command;
        self.last_activity = now;
        vec![
            SmEffect::ModeChanged(ModeSummary::Command),
            SmEffect::Beep(BeepKind::Wake),
        ]
    }

    /// Chuyển sang / thoát khỏi trạng thái `Paused` (tray hoặc phím tắt người chăm sóc).
    pub fn toggle_pause(&mut self, now: Instant) -> Vec<SmEffect> {
        match self.mode {
            Mode::Paused => {
                self.mode = Mode::Sleeping;
                self.last_activity = now;
                vec![
                    SmEffect::ModeChanged(ModeSummary::Sleeping),
                    SmEffect::Beep(BeepKind::Wake),
                ]
            }
            _ => {
                self.mode = Mode::Paused;
                vec![
                    SmEffect::ReleaseKeys,
                    SmEffect::ModeChanged(ModeSummary::Paused),
                    SmEffect::Beep(BeepKind::Sleep),
                ]
            }
        }
    }

    /// Chuyển trực tiếp sang một chế độ từ menu System Tray.
    pub fn set_mode_from_tray(&mut self, target: TargetMode, now: Instant) -> Vec<SmEffect> {
        self.last_activity = now;
        let (new_mode, beep) = match target {
            TargetMode::Sleeping => (Mode::Sleeping, BeepKind::Sleep),
            TargetMode::Command => (Mode::Command, BeepKind::Wake),
            TargetMode::Dictation => (Mode::Dictation, BeepKind::Ok),
            TargetMode::Grid => (Mode::Grid, BeepKind::Ok),
        };
        let summary = new_mode.summary();
        self.mode = new_mode;
        vec![SmEffect::ModeChanged(summary), SmEffect::Beep(beep)]
    }

    /// Đổi ngôn ngữ dictation trực tiếp từ menu System Tray.
    pub fn set_language_from_tray(&mut self, lang: LangChoice) -> Vec<SmEffect> {
        self.dictation_lang = lang;
        vec![
            SmEffect::DictationLangChanged(lang),
            SmEffect::Beep(BeepKind::Ok),
        ]
    }

    /// Xử lý định kỳ (kiểm tra timeout 5 s của `Confirm` và idle timeout của `Command`).
    pub fn on_tick(&mut self, now: Instant) -> Vec<SmEffect> {
        match &self.mode {
            Mode::Confirm(pending) if now >= pending.deadline => {
                let id = pending.command_id.clone();
                self.mode = Mode::Command;
                self.last_activity = now;
                vec![
                    SmEffect::ModeChanged(ModeSummary::Command),
                    SmEffect::Beep(BeepKind::Sleep),
                    SmEffect::StatusMessage(format!(
                        "Đã hủy lệnh '{id}' (hết 5 giây chờ xác nhận)"
                    )),
                ]
            }
            Mode::Command => {
                if let Some(limit) = self.command_idle_timeout
                    && now.duration_since(self.last_activity) >= limit
                {
                    self.mode = Mode::Sleeping;
                    return vec![
                        SmEffect::ReleaseKeys,
                        SmEffect::ModeChanged(ModeSummary::Sleeping),
                        SmEffect::Beep(BeepKind::Sleep),
                    ];
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }

    /// Xử lý một lệnh đã khớp từ `CommandMatcher` trong chế độ hiện tại.
    pub fn on_command(
        &mut self,
        command_id: &str,
        dangerous: bool,
        action: Action,
        now: Instant,
    ) -> Vec<SmEffect> {
        if matches!(self.mode, Mode::Paused) {
            return Vec::new();
        }
        self.last_activity = now;

        // 1. Lệnh khẩn cấp toàn cục luôn có hiệu lực ở mọi chế độ hoạt động.
        if let Action::Builtin { ref name } = action {
            match name {
                BuiltinCmd::ReleaseKeys => {
                    return vec![SmEffect::ReleaseKeys, SmEffect::Beep(BeepKind::Ok)];
                }
                BuiltinCmd::Stop | BuiltinCmd::Cancel => {
                    let prev = self.mode.summary();
                    if prev != ModeSummary::Sleeping && prev != ModeSummary::Command {
                        self.mode = Mode::Command;
                        return vec![
                            SmEffect::ReleaseKeys,
                            SmEffect::ModeChanged(ModeSummary::Command),
                            SmEffect::Beep(BeepKind::Ok),
                        ];
                    }
                    return vec![SmEffect::ReleaseKeys, SmEffect::Beep(BeepKind::Ok)];
                }
                BuiltinCmd::ConfirmYes => {
                    if let Mode::Confirm(pending) = std::mem::replace(&mut self.mode, Mode::Command)
                    {
                        return vec![
                            SmEffect::ModeChanged(ModeSummary::Command),
                            SmEffect::Beep(BeepKind::Ok),
                            SmEffect::Execute(pending.action),
                        ];
                    }
                    return Vec::new();
                }
                BuiltinCmd::ConfirmNo => {
                    if matches!(self.mode, Mode::Confirm(_)) {
                        self.mode = Mode::Command;
                        return vec![
                            SmEffect::ModeChanged(ModeSummary::Command),
                            SmEffect::Beep(BeepKind::Sleep),
                        ];
                    }
                    return Vec::new();
                }
                _ => {}
            }
        }

        // Nếu đang chờ xác nhận mà nhận lệnh lạ -> bỏ qua.
        if matches!(self.mode, Mode::Confirm(_)) {
            return Vec::new();
        }

        // 2. Chuyển chế độ / chuyển ngôn ngữ.
        if let Action::Mode { to } = action {
            return self.transition_to(to);
        }
        if let Action::Language { to } = action {
            self.dictation_lang = to;
            return vec![
                SmEffect::DictationLangChanged(to),
                SmEffect::Beep(BeepKind::Ok),
            ];
        }

        // 3. Lệnh nguy hiểm (hoặc chế độ confirm_all_commands) -> chuyển sang `Confirm` chờ 5 s.
        let needs_confirm =
            dangerous || (self.confirm_all_commands && !matches!(action, Action::Builtin { .. }));
        if needs_confirm {
            self.mode = Mode::Confirm(PendingConfirm {
                command_id: command_id.to_string(),
                action,
                deadline: now + CONFIRM_TIMEOUT,
            });
            return vec![
                SmEffect::ModeChanged(ModeSummary::Confirm),
                SmEffect::PromptConfirm {
                    command_id: command_id.to_string(),
                },
                SmEffect::Beep(BeepKind::Unknown),
            ];
        }

        // 4. Thực thi trực tiếp.
        vec![SmEffect::Beep(BeepKind::Ok), SmEffect::Execute(action)]
    }

    fn transition_to(&mut self, to: TargetMode) -> Vec<SmEffect> {
        let mut effects = Vec::new();
        match to {
            TargetMode::Sleeping => {
                self.mode = Mode::Sleeping;
                effects.push(SmEffect::ReleaseKeys);
                effects.push(SmEffect::ModeChanged(ModeSummary::Sleeping));
                effects.push(SmEffect::Beep(BeepKind::Sleep));
            }
            TargetMode::Command => {
                self.mode = Mode::Command;
                effects.push(SmEffect::ModeChanged(ModeSummary::Command));
                effects.push(SmEffect::Beep(BeepKind::Ok));
            }
            TargetMode::Dictation => {
                self.mode = Mode::Dictation;
                effects.push(SmEffect::ModeChanged(ModeSummary::Dictation));
                effects.push(SmEffect::Beep(BeepKind::Ok));
            }
            TargetMode::Grid => {
                self.mode = Mode::Grid;
                effects.push(SmEffect::ModeChanged(ModeSummary::Grid));
                effects.push(SmEffect::Beep(BeepKind::Ok));
            }
        }
        effects
    }
}

#[cfg(test)]
mod tests {
    use core_input::KeyCombo;

    use super::*;

    #[test]
    fn dangerous_command_requires_confirm_and_cancels_after_5s() {
        let t0 = Instant::now();
        let mut sm = ModeStateMachine::new(LangChoice::Vi, 30, false, t0);
        sm.on_wake(t0);
        assert_eq!(sm.mode_summary(), ModeSummary::Command);

        let close_action = Action::Key {
            combo: KeyCombo::parse("Alt+F4").unwrap(),
            repeat: 1,
        };
        let eff = sm.on_command("window.close", true, close_action.clone(), t0);
        assert_eq!(sm.mode_summary(), ModeSummary::Confirm);
        assert!(
            eff.iter()
                .any(|e| matches!(e, SmEffect::PromptConfirm { .. }))
        );

        // Sau 3 s vẫn đang chờ xác nhận
        assert!(sm.on_tick(t0 + Duration::from_secs(3)).is_empty());
        assert_eq!(sm.mode_summary(), ModeSummary::Confirm);

        // Sau 5 s tự hủy về Command
        let timeout_eff = sm.on_tick(t0 + Duration::from_secs(5));
        assert_eq!(sm.mode_summary(), ModeSummary::Command);
        assert!(
            timeout_eff
                .iter()
                .any(|e| matches!(e, SmEffect::ModeChanged(ModeSummary::Command)))
        );

        // Thử lại và nói "đồng ý" -> thực thi action
        let t1 = t0 + Duration::from_secs(6);
        sm.on_command("window.close", true, close_action.clone(), t1);
        let yes_eff = sm.on_command(
            "confirm.yes",
            true,
            Action::Builtin {
                name: BuiltinCmd::ConfirmYes,
            },
            t1 + Duration::from_secs(1),
        );
        assert_eq!(sm.mode_summary(), ModeSummary::Command);
        assert!(yes_eff.contains(&SmEffect::Execute(close_action)));
    }

    #[test]
    fn emergency_stop_escapes_dictation_and_idle_returns_to_sleep() {
        let t0 = Instant::now();
        let mut sm = ModeStateMachine::new(LangChoice::Vi, 30, false, t0);
        sm.on_wake(t0);
        sm.on_command(
            "mode.dictation.start",
            false,
            Action::Mode {
                to: TargetMode::Dictation,
            },
            t0,
        );
        assert_eq!(sm.mode_summary(), ModeSummary::Dictation);

        sm.on_command(
            "emergency.stop",
            false,
            Action::Builtin {
                name: BuiltinCmd::Stop,
            },
            t0 + Duration::from_secs(2),
        );
        assert_eq!(sm.mode_summary(), ModeSummary::Command);

        let idle_eff = sm.on_tick(t0 + Duration::from_secs(33));
        assert_eq!(sm.mode_summary(), ModeSummary::Sleeping);
        assert!(idle_eff.contains(&SmEffect::ReleaseKeys));

        sm.toggle_pause(t0 + Duration::from_secs(34));
        assert_eq!(sm.mode_summary(), ModeSummary::Paused);
        sm.toggle_pause(t0 + Duration::from_secs(35));
        assert_eq!(sm.mode_summary(), ModeSummary::Sleeping);
    }
}
