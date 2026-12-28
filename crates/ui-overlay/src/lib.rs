#![deny(unsafe_op_in_unsafe_fn)]

//! Giao diện Win32 thuần: phản hồi âm thanh (beep tổng hợp trong RAM + TTS),
//! và (Phase 3–4) UI thread, Status Bar pill, Mouse Grid overlay, System Tray.

pub mod feedback;

pub use feedback::Beeper;
