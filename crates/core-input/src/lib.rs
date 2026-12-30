#![deny(unsafe_op_in_unsafe_fn)]

//! Thực thi đầu vào Windows: `SendInput` (chuột đa màn hình, bàn phím VK/scancode,
//! `ModifierGuard` RAII), gõ Unicode NFC, clipboard fallback, phát hiện IME và UIPI.

pub mod action;
pub mod error;
pub mod executor;
pub mod keys;
pub mod traits;
#[cfg(windows)]
pub mod win;

pub use action::{
    Action, BuiltinCmd, GridOp, InjectStrategy, KeyCode, KeyCombo, MouseButton, ScrollDir,
};
pub use error::InputError;
pub use executor::{ExecOutcome, ExecutorConfig, InputExecutor};
pub use keys::{ModifierGuard, send_combo_safely};
pub use traits::{
    AppLauncher, ClipboardAccess, ForegroundInfo, ForegroundProbe, ImeDetector, KeyboardBackend,
    MouseBackend, TextInjector,
};

#[cfg(windows)]
pub type WinExecutor = InputExecutor<
    win::sendinput::WinMouseBackend,
    win::sendinput::WinKeyboardBackend,
    win::unicode_text::WinTextInjector,
    win::launch::WinAppLauncher,
    win::uipi::WinForegroundProbe,
    win::ime_detect::WinImeDetector,
>;

#[cfg(windows)]
#[must_use]
pub fn create_windows_executor(cfg: ExecutorConfig) -> WinExecutor {
    let probe = win::uipi::WinForegroundProbe::new();
    tracing::info!(
        privilege = probe.privilege_label(),
        "Initialized Windows InputExecutor"
    );
    InputExecutor::new(
        win::sendinput::WinMouseBackend,
        win::sendinput::WinKeyboardBackend,
        win::unicode_text::WinTextInjector,
        win::launch::WinAppLauncher,
        probe,
        win::ime_detect::WinImeDetector,
        cfg,
    )
}
