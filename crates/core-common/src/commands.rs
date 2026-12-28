use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::error::CommonError;
use crate::mode::Lang;

pub const COMMANDS_SCHEMA_VERSION: u32 = 1;

/// Tệp cấu hình `commands.toml` (user) hoặc `commands.default.toml` (built-in).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandsFile {
    #[serde(default = "default_schema_version")]
    pub schema_version: u32,
    #[serde(default)]
    pub command: Vec<CommandDef>,
}

fn default_schema_version() -> u32 {
    COMMANDS_SCHEMA_VERSION
}

impl Default for CommandsFile {
    fn default() -> Self {
        Self {
            schema_version: COMMANDS_SCHEMA_VERSION,
            command: Vec::new(),
        }
    }
}

impl CommandsFile {
    pub fn parse_toml(content: &str) -> Result<Self, CommonError> {
        Ok(toml::from_str(content)?)
    }

    pub fn load_from_path(path: &Path) -> Result<Self, CommonError> {
        let content = std::fs::read_to_string(path).map_err(|source| CommonError::Io {
            path: path.to_path_buf(),
            source,
        })?;
        Self::parse_toml(&content)
    }

    /// Gộp danh sách lệnh của người dùng chồng lên lệnh mặc định theo `id`.
    /// Lệnh có `disabled = true` sẽ bị loại khỏi tập lệnh hiệu lực.
    #[must_use]
    pub fn merge(default_cmds: &Self, user_cmds: &Self) -> Vec<CommandDef> {
        let mut order: Vec<String> = Vec::new();
        let mut map: BTreeMap<String, CommandDef> = BTreeMap::new();

        for cmd in &default_cmds.command {
            if !map.contains_key(&cmd.id) {
                order.push(cmd.id.clone());
            }
            map.insert(cmd.id.clone(), cmd.clone());
        }
        for cmd in &user_cmds.command {
            if !map.contains_key(&cmd.id) {
                order.push(cmd.id.clone());
            }
            map.insert(cmd.id.clone(), cmd.clone());
        }

        order
            .into_iter()
            .filter_map(|id| map.remove(&id))
            .filter(|cmd| !cmd.disabled)
            .collect()
    }
}

/// Định nghĩa một lệnh giọng nói trong `commands.toml`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CommandDef {
    pub id: String,
    #[serde(default)]
    pub phrases: Phrases,
    #[serde(default)]
    pub aliases: Vec<String>,
    #[serde(default = "default_modes")]
    pub modes: Vec<String>,
    #[serde(default)]
    pub slots: BTreeMap<String, SlotDef>,
    #[serde(default)]
    pub dangerous: bool,
    #[serde(default)]
    pub disabled: bool,
    #[serde(default)]
    pub min_confidence: Option<f32>,
    pub action: ActionSpec,
}

fn default_modes() -> Vec<String> {
    vec!["command".to_string()]
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Phrases {
    #[serde(default)]
    pub vi: Vec<String>,
    #[serde(default)]
    pub en: Vec<String>,
}

impl Phrases {
    #[must_use]
    pub fn for_lang(&self, lang: Lang) -> &[String] {
        match lang {
            Lang::Vi => &self.vi,
            Lang::En => &self.en,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotDef {
    pub kind: SlotKind,
    #[serde(default = "default_slot_min")]
    pub min: i64,
    #[serde(default = "default_slot_max")]
    pub max: i64,
    #[serde(default = "default_slot_default")]
    pub default: i64,
}

fn default_slot_min() -> i64 {
    1
}
fn default_slot_max() -> i64 {
    20
}
fn default_slot_default() -> i64 {
    1
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SlotKind {
    Number,
}

/// Giá trị số nguyên hoặc tham chiếu slot `"{n}"` trong TOML.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum IntOrSlot {
    Int(i32),
    Slot(String),
}

impl IntOrSlot {
    /// Giải giá trị thực tế theo bảng slot đã bắt được (hoặc giá trị mặc định).
    #[must_use]
    pub fn resolve(&self, bound_slots: &BTreeMap<String, i64>, fallback: i32) -> i32 {
        match self {
            Self::Int(v) => *v,
            Self::Slot(expr) => {
                let trimmed = expr.trim();
                if let Some(name) = trimmed.strip_prefix('{').and_then(|s| s.strip_suffix('}'))
                    && let Some(&val) = bound_slots.get(name)
                {
                    return val as i32;
                }
                trimmed.parse::<i32>().unwrap_or(fallback)
            }
        }
    }
}

/// Đặc tả hành động theo mục 6.2 của đặc tả cấu hình.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ActionSpec {
    Click {
        #[serde(default = "default_left")]
        button: String,
        #[serde(default = "default_one_u8")]
        count: u8,
    },
    MouseDown {
        #[serde(default = "default_left")]
        button: String,
    },
    MouseUp {
        #[serde(default = "default_left")]
        button: String,
    },
    Move {
        x: IntOrSlot,
        y: IntOrSlot,
        #[serde(default)]
        relative: bool,
    },
    DragMark,
    DragDrop,
    Scroll {
        direction: String,
        #[serde(default = "default_scroll_amount")]
        amount: IntOrSlot,
    },
    Key {
        combo: String,
        #[serde(default = "default_one_slot")]
        repeat: IntOrSlot,
    },
    KeyHold {
        key: String,
    },
    KeyRelease {
        key: String,
    },
    Type {
        text: String,
    },
    Launch {
        target: String,
        #[serde(default)]
        args: Vec<String>,
        #[serde(default)]
        working_dir: Option<String>,
    },
    Mode {
        to: String,
    },
    Language {
        to: String,
    },
    Grid {
        op: String,
        #[serde(default)]
        value: Option<IntOrSlot>,
    },
    Repeat {
        #[serde(default = "default_one_slot")]
        times: IntOrSlot,
    },
    Delay {
        ms: u32,
    },
    Sequence {
        steps: Vec<ActionSpec>,
    },
    Builtin {
        name: String,
    },
}

fn default_left() -> String {
    "left".to_string()
}
fn default_one_u8() -> u8 {
    1
}
fn default_one_slot() -> IntOrSlot {
    IntOrSlot::Int(1)
}
fn default_scroll_amount() -> IntOrSlot {
    IntOrSlot::Int(3)
}

/// Đổi tên file cấu hình hỏng thành `<stem>.broken-<epoch_secs>.toml` để tránh mất dữ liệu người dùng.
pub fn backup_broken_file(path: &Path) -> Result<Option<std::path::PathBuf>, CommonError> {
    if !path.exists() {
        return Ok(None);
    }
    let ts = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("config");
    let backup = path.with_file_name(format!("{stem}.broken-{ts}.toml"));
    std::fs::rename(path, &backup).map_err(|source| CommonError::Io {
        path: backup.clone(),
        source,
    })?;
    Ok(Some(backup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_user_overrides_and_disables() {
        let def = CommandsFile::parse_toml(
            r#"
schema_version = 1
[[command]]
id = "a"
phrases.vi = ["một"]
action = { type = "click", button = "left", count = 1 }

[[command]]
id = "b"
phrases.vi = ["hai"]
action = { type = "builtin", name = "sleep" }
"#,
        )
        .unwrap();

        let usr = CommandsFile::parse_toml(
            r#"
schema_version = 1
[[command]]
id = "b"
disabled = true
action = { type = "builtin", name = "sleep" }

[[command]]
id = "c"
phrases.vi = ["ba"]
action = { type = "launch", target = "notepad.exe" }
"#,
        )
        .unwrap();

        let merged = CommandsFile::merge(&def, &usr);
        let ids: Vec<&str> = merged.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, vec!["a", "c"]);
    }
}
