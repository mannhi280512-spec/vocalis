#![deny(unsafe_op_in_unsafe_fn)]

//! Giao diện Win32 thuần: UI thread, Status Bar pill, Mouse Grid overlay,
//! DPI/Monitors, RAII wrappers và phản hồi âm thanh (beep WAV trong RAM + TTS).

pub mod agent_fx;
pub mod dpi;
pub mod error;
pub mod feedback;
pub mod grid;
pub mod monitors;
pub mod raii;
pub mod status_bar;
pub mod tray;
pub mod ui_thread;

pub use agent_fx::{
    AgentEffectStyle, AgentImpactEvent, AgentPlanPreview, AgentStepKind, AgentWaypoint,
    sample_smooth_path,
};
pub use dpi::{current_gdi_object_count, enable_per_monitor_v2, is_system_high_contrast};
pub use error::UiError;
pub use feedback::{Beeper, TtsEngine};
pub use grid::{GridCell, GridMode, GridModel, RectPx};
pub use monitors::{
    MonitorInfo, current_cursor_pos, enum_monitors, monitor_for_cursor, monitor_for_point,
    union_monitor_rect,
};
pub use status_bar::{OverlayPosition, OverlayTheme, StatusBarState};
pub use tray::TrayAction;
pub use ui_thread::{SelfTestReport, UiCmd, UiEvent, UiOverlayHandle, UiRuntime, UiSpawnOptions};
