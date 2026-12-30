use std::collections::BTreeMap;

use core_common::{ActionSpec, LangChoice, TargetMode};

use crate::error::InputError;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

impl MouseButton {
    #[must_use]
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "right" => Self::Right,
            "middle" => Self::Middle,
            _ => Self::Left,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScrollDir {
    Up,
    Down,
    Left,
    Right,
}

impl ScrollDir {
    #[must_use]
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "up" => Self::Up,
            "left" => Self::Left,
            "right" => Self::Right,
            _ => Self::Down,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InjectStrategy {
    Auto,
    Unicode,
    Clipboard,
}

impl InjectStrategy {
    #[must_use]
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "unicode" => Self::Unicode,
            "clipboard" => Self::Clipboard,
            _ => Self::Auto,
        }
    }
}

/// Mã phím ảo chuẩn hóa (ánh xạ sang Windows VK code, không phụ thuộc layout bàn phím).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct KeyCode(pub u16);

impl KeyCode {
    pub const CTRL: Self = Self(0x11);
    pub const ALT: Self = Self(0x12);
    pub const SHIFT: Self = Self(0x10);
    pub const LWIN: Self = Self(0x5B);
    pub const RWIN: Self = Self(0x5C);
    pub const BACKSPACE: Self = Self(0x08);
    pub const TAB: Self = Self(0x09);
    pub const ENTER: Self = Self(0x0D);
    pub const ESCAPE: Self = Self(0x1B);
    pub const SPACE: Self = Self(0x20);
    pub const LEFT: Self = Self(0x25);
    pub const UP: Self = Self(0x26);
    pub const RIGHT: Self = Self(0x27);
    pub const DOWN: Self = Self(0x28);

    #[must_use]
    pub const fn is_modifier(self) -> bool {
        matches!(self.0, 0x10 | 0x11 | 0x12 | 0x5B | 0x5C | 0xA0..=0xA5)
    }

    pub fn parse(token: &str) -> Result<Self, InputError> {
        let up = token.trim().to_ascii_uppercase();
        if up.len() == 1 {
            let b = up.as_bytes()[0];
            if b.is_ascii_uppercase() || b.is_ascii_digit() {
                return Ok(Self(u16::from(b)));
            }
        }
        if let Some(num) = up.strip_prefix('F')
            && let Ok(n) = num.parse::<u16>()
            && (1..=24).contains(&n)
        {
            return Ok(Self(0x70 + (n - 1)));
        }
        match up.as_str() {
            "CTRL" | "CONTROL" => Ok(Self::CTRL),
            "ALT" => Ok(Self::ALT),
            "SHIFT" => Ok(Self::SHIFT),
            "WIN" | "LWIN" => Ok(Self::LWIN),
            "RWIN" => Ok(Self::RWIN),
            "ENTER" | "RETURN" => Ok(Self::ENTER),
            "BACKSPACE" | "BS" => Ok(Self::BACKSPACE),
            "TAB" => Ok(Self::TAB),
            "ESC" | "ESCAPE" => Ok(Self::ESCAPE),
            "SPACE" => Ok(Self::SPACE),
            "DELETE" | "DEL" => Ok(Self(0x2E)),
            "INSERT" | "INS" => Ok(Self(0x2D)),
            "HOME" => Ok(Self(0x24)),
            "END" => Ok(Self(0x23)),
            "PAGEUP" | "PGUP" => Ok(Self(0x21)),
            "PAGEDOWN" | "PGDN" => Ok(Self(0x22)),
            "UP" => Ok(Self::UP),
            "DOWN" => Ok(Self::DOWN),
            "LEFT" => Ok(Self::LEFT),
            "RIGHT" => Ok(Self::RIGHT),
            "PRINTSCREEN" | "PRTSC" => Ok(Self(0x2C)),
            "CAPSLOCK" => Ok(Self(0x14)),
            "VOLUMEUP" => Ok(Self(0xAF)),
            "VOLUMEDOWN" => Ok(Self(0xAE)),
            "VOLUMEMUTE" => Ok(Self(0xAD)),
            "MEDIANEXT" => Ok(Self(0xB0)),
            "MEDIAPREV" => Ok(Self(0xB1)),
            "MEDIASTOP" => Ok(Self(0xB2)),
            "MEDIAPLAYPAUSE" => Ok(Self(0xB3)),
            _ => Err(InputError::InvalidKeyCombo(token.to_string())),
        }
    }
}

/// Tổ hợp phím đã phân tích (các phím modifier giữ trước + phím chính).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyCombo {
    pub modifiers: Vec<KeyCode>,
    pub key: KeyCode,
}

impl KeyCombo {
    pub fn parse(combo: &str) -> Result<Self, InputError> {
        let parts: Vec<&str> = combo
            .split('+')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            return Err(InputError::InvalidKeyCombo(combo.to_string()));
        }
        let mut codes = Vec::with_capacity(parts.len());
        for p in parts {
            codes.push(KeyCode::parse(p)?);
        }
        let key = codes
            .pop()
            .ok_or_else(|| InputError::InvalidKeyCombo(combo.to_string()))?;
        Ok(Self {
            modifiers: codes,
            key,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GridOp {
    Select(u32),
    NudgeLeft,
    NudgeRight,
    NudgeUp,
    NudgeDown,
    Back,
    Monitor(u32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuiltinCmd {
    Stop,
    Cancel,
    ReleaseKeys,
    ConfirmYes,
    ConfirmNo,
    ScratchThat,
    OpenSettings,
    ReadStatus,
    Other(String),
}

/// Hành động runtime đã giải giá trị slot, sẵn sàng đưa vào `InputExecutor` hoặc Router.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Click {
        button: MouseButton,
        count: u8,
    },
    MouseDown {
        button: MouseButton,
    },
    MouseUp {
        button: MouseButton,
    },
    Move {
        x: i32,
        y: i32,
        relative: bool,
    },
    DragMark,
    DragDrop,
    Scroll {
        direction: ScrollDir,
        amount: i32,
    },
    Key {
        combo: KeyCombo,
        repeat: u8,
    },
    KeyHold {
        key: KeyCode,
    },
    KeyRelease {
        key: KeyCode,
    },
    Type {
        text: String,
    },
    Launch {
        target: String,
        args: Vec<String>,
        working_dir: Option<String>,
    },
    Mode {
        to: TargetMode,
    },
    Language {
        to: LangChoice,
    },
    Grid {
        op: GridOp,
    },
    Repeat {
        times: u8,
    },
    Delay {
        ms: u32,
    },
    Sequence {
        steps: Vec<Action>,
    },
    Builtin {
        name: BuiltinCmd,
    },
}

impl Action {
    /// Giải `ActionSpec` từ `commands.toml` kèm giá trị slot đã trích xuất sang `Action` runtime.
    pub fn from_spec(spec: &ActionSpec, slots: &BTreeMap<String, i64>) -> Result<Self, InputError> {
        Ok(match spec {
            ActionSpec::Click { button, count } => Self::Click {
                button: MouseButton::from_str_lossy(button),
                count: (*count).max(1),
            },
            ActionSpec::MouseDown { button } => Self::MouseDown {
                button: MouseButton::from_str_lossy(button),
            },
            ActionSpec::MouseUp { button } => Self::MouseUp {
                button: MouseButton::from_str_lossy(button),
            },
            ActionSpec::Move { x, y, relative } => Self::Move {
                x: x.resolve(slots, 0),
                y: y.resolve(slots, 0),
                relative: *relative,
            },
            ActionSpec::DragMark => Self::DragMark,
            ActionSpec::DragDrop => Self::DragDrop,
            ActionSpec::Scroll { direction, amount } => Self::Scroll {
                direction: ScrollDir::from_str_lossy(direction),
                amount: amount.resolve(slots, 3).clamp(1, 50),
            },
            ActionSpec::Key { combo, repeat } => Self::Key {
                combo: KeyCombo::parse(combo)?,
                repeat: repeat.resolve(slots, 1).clamp(1, 50) as u8,
            },
            ActionSpec::KeyHold { key } => Self::KeyHold {
                key: KeyCode::parse(key)?,
            },
            ActionSpec::KeyRelease { key } => Self::KeyRelease {
                key: KeyCode::parse(key)?,
            },
            ActionSpec::Type { text } => Self::Type { text: text.clone() },
            ActionSpec::Launch {
                target,
                args,
                working_dir,
            } => Self::Launch {
                target: target.clone(),
                args: args.clone(),
                working_dir: working_dir.clone(),
            },
            ActionSpec::Mode { to } => {
                let target = match to.trim().to_ascii_lowercase().as_str() {
                    "sleeping" => TargetMode::Sleeping,
                    "dictation" => TargetMode::Dictation,
                    "grid" => TargetMode::Grid,
                    _ => TargetMode::Command,
                };
                Self::Mode { to: target }
            }
            ActionSpec::Language { to } => {
                let lang = match to.trim().to_ascii_lowercase().as_str() {
                    "en" => LangChoice::En,
                    "auto" => LangChoice::Auto,
                    _ => LangChoice::Vi,
                };
                Self::Language { to: lang }
            }
            ActionSpec::Grid { op, value } => {
                let v = value
                    .as_ref()
                    .map(|s| s.resolve(slots, 1))
                    .unwrap_or(1)
                    .max(1) as u32;
                let parsed = match op.trim().to_ascii_lowercase().as_str() {
                    "select" => GridOp::Select(v),
                    "nudge_left" => GridOp::NudgeLeft,
                    "nudge_right" => GridOp::NudgeRight,
                    "nudge_up" => GridOp::NudgeUp,
                    "nudge_down" => GridOp::NudgeDown,
                    "monitor" => GridOp::Monitor(v),
                    _ => GridOp::Back,
                };
                Self::Grid { op: parsed }
            }
            ActionSpec::Repeat { times } => Self::Repeat {
                times: times.resolve(slots, 1).clamp(1, 20) as u8,
            },
            ActionSpec::Delay { ms } => Self::Delay { ms: *ms },
            ActionSpec::Sequence { steps } => {
                let mut resolved = Vec::with_capacity(steps.len());
                for s in steps {
                    resolved.push(Self::from_spec(s, slots)?);
                }
                Self::Sequence { steps: resolved }
            }
            ActionSpec::Builtin { name } => {
                let cmd = match name.trim().to_ascii_lowercase().as_str() {
                    "stop" => BuiltinCmd::Stop,
                    "cancel" => BuiltinCmd::Cancel,
                    "release_keys" => BuiltinCmd::ReleaseKeys,
                    "confirm_yes" => BuiltinCmd::ConfirmYes,
                    "confirm_no" => BuiltinCmd::ConfirmNo,
                    "scratch_that" => BuiltinCmd::ScratchThat,
                    "open_settings" => BuiltinCmd::OpenSettings,
                    "read_status" => BuiltinCmd::ReadStatus,
                    other => BuiltinCmd::Other(other.to_string()),
                };
                Self::Builtin { name: cmd }
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_system_and_volume_key_combos() {
        for combo in [
            "Win",
            "Win+D",
            "Win+Up",
            "Win+Down",
            "Win+Left",
            "Win+Right",
            "Win+I",
            "Win+E",
            "Win+Tab",
            "Alt+Tab",
            "Alt+F4",
            "Ctrl+Shift+Escape",
            "Shift+Tab",
            "Space",
            "Delete",
            "PageUp",
            "PageDown",
            "Home",
            "End",
            "VolumeUp",
            "VolumeDown",
            "VolumeMute",
            "MediaPlayPause",
        ] {
            let parsed = KeyCombo::parse(combo).unwrap_or_else(|e| panic!("failed {combo}: {e}"));
            assert!(parsed.key.0 != 0);
        }
    }
}
