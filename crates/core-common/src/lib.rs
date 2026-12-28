#![forbid(unsafe_code)]

//! Các kiểu dữ liệu lõi, cấu hình, trạng thái chế độ, sự kiện và đường dẫn dùng chung.

pub mod commands;
pub mod config;
pub mod error;
pub mod events;
pub mod ipc;
pub mod mode;
pub mod paths;

pub use commands::{
    ActionSpec, CommandDef, CommandsFile, IntOrSlot, Phrases, SlotDef, SlotKind, backup_broken_file,
};
pub use config::Settings;
pub use error::CommonError;
pub use events::{
    AudioDeviceInfo, AudioEvent, AudioFault, BeepKind, MicStatus, SttEvent, WordConf,
};
pub use ipc::{
    BenchmarkDto, DeviceDto, EngineStatusDto, IpcCommand, IpcEvent, IpcRequest, IpcResponse,
    IpcServerMessage, ReloadConfigDto, SettingsNavAction, TestCommandDto, pipe_path_for_sid,
};
pub use mode::{Lang, LangChoice, ModeSummary, TargetMode};
pub use paths::VocalisPaths;
